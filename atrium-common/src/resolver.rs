mod cached;
mod throttled;

pub use self::cached::CachedResolver;
pub use self::throttled::ThrottledResolver;
use std::future::Future;

#[cfg_attr(not(target_arch = "wasm32"), trait_variant::make(Send))]
pub trait Resolver {
    type Input: ?Sized;
    type Output;
    type Error;

    fn resolve(
        &self,
        input: &Self::Input,
    ) -> impl Future<Output = core::result::Result<Self::Output, Self::Error>>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::cached::r#impl::{Cache, CacheImpl};
    use crate::types::cached::{CacheConfig, Cacheable};
    use crate::types::throttled::Throttleable;
    use std::collections::HashMap;
    use std::sync::Arc;
    use std::time::Duration;
    use tokio::sync::RwLock;
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test;

    #[cfg(not(target_arch = "wasm32"))]
    async fn sleep(duration: Duration) {
        tokio::time::sleep(duration).await;
    }

    #[cfg(target_arch = "wasm32")]
    async fn sleep(duration: Duration) {
        gloo_timers::future::sleep(duration).await;
    }

    #[derive(Debug, PartialEq)]
    struct Error;

    type Result<T> = core::result::Result<T, Error>;

    struct MockResolver {
        data: HashMap<String, String>,
        counts: Arc<RwLock<HashMap<String, usize>>>,
    }

    impl Resolver for MockResolver {
        type Input = String;
        type Output = String;
        type Error = Error;

        async fn resolve(&self, input: &Self::Input) -> Result<Self::Output> {
            sleep(Duration::from_millis(10)).await;
            *self.counts.write().await.entry(input.clone()).or_default() += 1;
            if let Some(value) = self.data.get(input) { Ok(value.clone()) } else { Err(Error) }
        }
    }

    fn mock_resolver(counts: Arc<RwLock<HashMap<String, usize>>>) -> MockResolver {
        MockResolver {
            data: [
                (String::from("k1"), String::from("v1")),
                (String::from("k2"), String::from("v2")),
            ]
            .into_iter()
            .collect(),
            counts,
        }
    }

    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    #[cfg_attr(not(target_arch = "wasm32"), tokio::test)]
    async fn test_no_cached() {
        let counts = Arc::new(RwLock::new(HashMap::new()));
        let resolver = mock_resolver(counts.clone());
        for (input, expected) in [
            ("k1", Some("v1")),
            ("k2", Some("v2")),
            ("k2", Some("v2")),
            ("k1", Some("v1")),
            ("k3", None),
            ("k1", Some("v1")),
            ("k3", None),
        ] {
            let result = resolver.resolve(&input.to_string()).await;
            match expected {
                Some(value) => assert_eq!(result.expect("failed to resolve"), value),
                None => assert_eq!(result.expect_err("succesfully resolved"), Error),
            }
        }
        assert_eq!(
            *counts.read().await,
            [(String::from("k1"), 3), (String::from("k2"), 2), (String::from("k3"), 2),]
                .into_iter()
                .collect()
        );
    }

    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    #[cfg_attr(not(target_arch = "wasm32"), tokio::test)]
    async fn test_cached() {
        let counts = Arc::new(RwLock::new(HashMap::new()));
        let resolver = mock_resolver(counts.clone()).cached(CacheImpl::new(CacheConfig::default()));
        for (input, expected) in [
            ("k1", Some("v1")),
            ("k2", Some("v2")),
            ("k2", Some("v2")),
            ("k1", Some("v1")),
            ("k3", None),
            ("k1", Some("v1")),
            ("k3", None),
        ] {
            let result = resolver.resolve(&input.to_string()).await;
            match expected {
                Some(value) => assert_eq!(result.expect("failed to resolve"), value),
                None => assert_eq!(result.expect_err("succesfully resolved"), Error),
            }
        }
        assert_eq!(
            *counts.read().await,
            [(String::from("k1"), 1), (String::from("k2"), 1), (String::from("k3"), 2),]
                .into_iter()
                .collect()
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), tokio::test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    async fn test_cached_with_max_capacity() {
        let counts = Arc::new(RwLock::new(HashMap::new()));
        let resolver = mock_resolver(counts.clone())
            .cached(CacheImpl::new(CacheConfig { max_capacity: Some(1), ..Default::default() }));
        for (input, expected) in [
            ("k1", Some("v1")),
            ("k2", Some("v2")),
            ("k2", Some("v2")),
            ("k1", Some("v1")),
            ("k3", None),
            ("k1", Some("v1")),
            ("k3", None),
        ] {
            let result = resolver.resolve(&input.to_string()).await;
            match expected {
                Some(value) => assert_eq!(result.expect("failed to resolve"), value),
                None => assert_eq!(result.expect_err("succesfully resolved"), Error),
            }
        }
        assert_eq!(
            *counts.read().await,
            [(String::from("k1"), 2), (String::from("k2"), 1), (String::from("k3"), 2),]
                .into_iter()
                .collect()
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), tokio::test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    async fn test_cached_with_time_to_live() {
        let counts = Arc::new(RwLock::new(HashMap::new()));
        let resolver = mock_resolver(counts.clone()).cached(CacheImpl::new(CacheConfig {
            time_to_live: Some(Duration::from_millis(10)),
            ..Default::default()
        }));
        for _ in 0..10 {
            let result = resolver.resolve(&String::from("k1")).await;
            assert_eq!(result.expect("failed to resolve"), "v1");
        }
        sleep(Duration::from_millis(10)).await;
        for _ in 0..10 {
            let result = resolver.resolve(&String::from("k1")).await;
            assert_eq!(result.expect("failed to resolve"), "v1");
        }
        assert_eq!(*counts.read().await, [(String::from("k1"), 2)].into_iter().collect());
    }

    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
    #[cfg_attr(not(target_arch = "wasm32"), tokio::test)]
    async fn test_throttled() {
        let counts = Arc::new(RwLock::new(HashMap::new()));
        let resolver = Arc::new(mock_resolver(counts.clone()).throttled());

        let mut handles = Vec::new();
        for (input, expected) in [
            ("k1", Some("v1")),
            ("k2", Some("v2")),
            ("k2", Some("v2")),
            ("k1", Some("v1")),
            ("k3", None),
            ("k1", Some("v1")),
            ("k3", None),
        ] {
            let resolver = resolver.clone();
            handles.push(async move { (resolver.resolve(&input.to_string()).await, expected) });
        }
        for (result, expected) in futures::future::join_all(handles).await {
            let result = result.and_then(|opt| opt.ok_or(Error));

            match expected {
                Some(value) => {
                    assert_eq!(result.expect("failed to resolve"), value)
                }
                None => assert_eq!(result.expect_err("succesfully resolved"), Error),
            }
        }
        assert_eq!(
            *counts.read().await,
            [(String::from("k1"), 1), (String::from("k2"), 1), (String::from("k3"), 2),]
                .into_iter()
                .collect()
        );
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[tokio::test]
    async fn test_throttled_cancelled_leader_does_not_hang() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use tokio::sync::Notify;

        struct GatedResolver {
            started: Arc<Notify>,
            release: Arc<Notify>,
            calls: Arc<AtomicUsize>,
        }

        impl Resolver for GatedResolver {
            type Input = String;
            type Output = String;
            type Error = Error;

            async fn resolve(&self, _: &Self::Input) -> Result<Self::Output> {
                self.calls.fetch_add(1, Ordering::SeqCst);
                self.started.notify_one();
                self.release.notified().await;
                Ok(String::from("v1"))
            }
        }

        let started = Arc::new(Notify::new());
        let release = Arc::new(Notify::new());
        let calls = Arc::new(AtomicUsize::new(0));
        let resolver = Arc::new(
            GatedResolver {
                started: started.clone(),
                release: release.clone(),
                calls: calls.clone(),
            }
            .throttled(),
        );

        let leader_resolver = resolver.clone();
        let leader =
            tokio::spawn(async move { leader_resolver.resolve(&String::from("k1")).await });
        // Wait until the leader is inside the inner lookup with its pending entry installed.
        tokio::time::timeout(Duration::from_secs(1), started.notified())
            .await
            .expect("leader should start");
        leader.abort();
        let _ = leader.await;
        // The leader is gone; its permit lets the next inner lookup finish.
        release.notify_one();

        let result =
            tokio::time::timeout(Duration::from_millis(500), resolver.resolve(&String::from("k1")))
                .await
                .expect("a cancelled leader left the key pending forever")
                .expect("failed to resolve");
        assert_eq!(result, Some(String::from("v1")));
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[tokio::test]
    async fn test_throttled_failure_is_not_cached_as_none_by_followers() {
        let counts = Arc::new(RwLock::new(HashMap::new()));
        let resolver = Arc::new(
            mock_resolver(counts.clone())
                .throttled()
                .cached(CacheImpl::new(CacheConfig::default())),
        );
        let key = String::from("k3");
        let (leader, follower) =
            futures::future::join(resolver.resolve(&key), resolver.resolve(&key)).await;
        assert!(leader.is_err(), "the leader should see its error");
        assert!(follower.is_err(), "a follower must not receive Ok(None) when the leader failed");
        let third = resolver.resolve(&key).await;
        assert!(third.is_err(), "a failed lookup was cached as not found");
        assert_eq!(*counts.read().await, [(String::from("k3"), 3)].into_iter().collect());
    }
}
