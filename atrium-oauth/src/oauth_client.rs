use crate::{
    constants::FALLBACK_ALG,
    error::{Error, Result},
    keyset::Keyset,
    oauth_session::OAuthSession,
    resolver::{OAuthResolver, OAuthResolverConfig},
    server_agent::{OAuthRequest, OAuthServerAgent, OAuthServerFactory},
    store::{
        session::{Session, SessionStore},
        session_registry::SessionRegistry,
        state::{InternalStateData, StateStore},
    },
    types::{
        AuthorizationCodeChallengeMethod, AuthorizationResponseType, AuthorizeOptions,
        CallbackOptions, CallbackParams, OAuthAuthorizationServerMetadata, OAuthClientMetadata,
        OAuthPusehedAuthorizationRequestResponse, PushedAuthorizationRequestParameters,
        TryIntoOAuthClientMetadata,
    },
    utils::{compare_algos, generate_key, generate_nonce},
};
use atrium_api::{
    did_doc::DidDocument,
    types::string::{Did, Handle},
};
use atrium_common::resolver::Resolver;
use atrium_xrpc::HttpClient;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use jose_jwk::{Jwk, JwkSet, Key};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::sync::Arc;

#[cfg(feature = "default-client")]
pub struct OAuthClientConfig<S0, S1, M, D, H>
where
    M: TryIntoOAuthClientMetadata,
{
    // Config
    pub client_metadata: M,
    pub keys: Option<Vec<Jwk>>,
    // Stores
    pub state_store: S0,
    pub session_store: S1,
    // Services
    pub resolver: OAuthResolverConfig<D, H>,
}

#[cfg(not(feature = "default-client"))]
pub struct OAuthClientConfig<S0, S1, T, M, D, H>
where
    M: TryIntoOAuthClientMetadata,
{
    // Config
    pub client_metadata: M,
    pub keys: Option<Vec<Jwk>>,
    // Stores
    pub state_store: S0,
    pub session_store: S1,
    // Services
    pub resolver: OAuthResolverConfig<D, H>,
    // Others
    pub http_client: T,
}

/// An OAuth client for AT Protocol.
///
/// This client is used to process OAuth flows with AT Protocol.
#[cfg(feature = "default-client")]
pub struct OAuthClient<S0, S1, D, H, T = crate::http_client::default::DefaultHttpClient>
where
    T: HttpClient + Send + Sync + 'static,
    S1: SessionStore + Send + Sync + 'static,
    S1::Error: std::error::Error + Send + Sync + 'static,
{
    pub client_metadata: OAuthClientMetadata,
    keyset: Option<Keyset>,
    resolver: Arc<OAuthResolver<T, D, H>>,
    server_factory: Arc<OAuthServerFactory<T, D, H>>,
    state_store: S0,
    session_registry: Arc<SessionRegistry<S1, T, D, H>>,
    http_client: Arc<T>,
}

#[cfg(not(feature = "default-client"))]
pub struct OAuthClient<S0, S1, D, H, T>
where
    T: HttpClient + Send + Sync + 'static,
    S1: SessionStore + Send + Sync + 'static,
    S1::Error: std::error::Error + Send + Sync + 'static,
{
    pub client_metadata: OAuthClientMetadata,
    keyset: Option<Keyset>,
    resolver: Arc<OAuthResolver<T, D, H>>,
    server_factory: Arc<OAuthServerFactory<T, D, H>>,
    state_store: S0,
    session_registry: Arc<SessionRegistry<S1, T, D, H>>,
    http_client: Arc<T>,
}

#[cfg(feature = "default-client")]
impl<S0, S1, D, H> OAuthClient<S0, S1, D, H, crate::http_client::default::DefaultHttpClient>
where
    S1: SessionStore + Send + Sync + 'static,
    S1::Error: std::error::Error + Send + Sync + 'static,
{
    /// Create a new OAuth client.
    pub fn new<M>(config: OAuthClientConfig<S0, S1, M, D, H>) -> Result<Self>
    where
        M: TryIntoOAuthClientMetadata<Error = crate::atproto::Error>,
    {
        let keyset = if let Some(keys) = config.keys { Some(keys.try_into()?) } else { None };
        let client_metadata = config.client_metadata.try_into_client_metadata(&keyset)?;
        let http_client = Arc::new(crate::http_client::default::DefaultHttpClient::default());
        let resolver = Arc::new(OAuthResolver::new(config.resolver, Arc::clone(&http_client)));
        let server_factory = Arc::new(OAuthServerFactory::new(
            client_metadata.clone(),
            Arc::clone(&resolver),
            Arc::clone(&http_client),
            keyset.clone(),
        ));
        let session_registry =
            Arc::new(SessionRegistry::new(config.session_store, Arc::clone(&server_factory)));
        Ok(Self {
            client_metadata,
            keyset,
            resolver,
            server_factory,
            state_store: config.state_store,
            session_registry,
            http_client,
        })
    }
}

#[cfg(not(feature = "default-client"))]
impl<S0, S1, D, H, T> OAuthClient<S0, S1, D, H, T>
where
    T: HttpClient + Send + Sync + 'static,
    S1: SessionStore + Send + Sync + 'static,
    S1::Error: std::error::Error + Send + Sync + 'static,
{
    pub fn new<M>(config: OAuthClientConfig<S0, S1, T, M, D, H>) -> Result<Self>
    where
        M: TryIntoOAuthClientMetadata<Error = crate::atproto::Error>,
    {
        let keyset = if let Some(keys) = config.keys { Some(keys.try_into()?) } else { None };
        let client_metadata = config.client_metadata.try_into_client_metadata(&keyset)?;
        let http_client = Arc::new(config.http_client);
        let resolver = Arc::new(OAuthResolver::new(config.resolver, Arc::clone(&http_client)));
        let server_factory = Arc::new(OAuthServerFactory::new(
            client_metadata.clone(),
            Arc::clone(&resolver),
            Arc::clone(&http_client),
            keyset.clone(),
        ));
        let session_registry =
            Arc::new(SessionRegistry::new(config.session_store, Arc::clone(&server_factory)));
        Ok(Self {
            client_metadata,
            keyset,
            resolver,
            server_factory,
            state_store: config.state_store,
            session_registry,
            http_client,
        })
    }
}

impl<S0, S1, D, H, T> OAuthClient<S0, S1, D, H, T>
where
    S0: StateStore + Send + Sync + 'static,
    S1: SessionStore + Send + Sync + 'static,
    D: Resolver<Input = Did, Output = DidDocument, Error = atrium_identity::Error> + Send + Sync,
    H: Resolver<Input = Handle, Output = Did, Error = atrium_identity::Error> + Send + Sync,
    T: HttpClient + Send + Sync + 'static,
    S0::Error: std::error::Error + Send + Sync + 'static,
    S1::Error: std::error::Error + Send + Sync + 'static,
{
    /// Get the jwks of the client.
    pub fn jwks(&self) -> JwkSet {
        self.keyset.as_ref().map(|keyset| keyset.public_jwks()).unwrap_or_default()
    }
    /// Start the authorization process.
    ///
    /// This method will return a URL that the user should be redirected to.
    pub async fn authorize(
        &self,
        input: impl AsRef<str>,
        options: AuthorizeOptions,
    ) -> Result<String> {
        let redirect_uri = if let Some(uri) = options.redirect_uri {
            if !self.client_metadata.redirect_uris.contains(&uri) {
                return Err(Error::Authorize("invalid redirect_uri".into()));
            }
            uri
        } else {
            self.client_metadata.redirect_uris[0].clone()
        };
        let (metadata, identity) = self.resolver.resolve(input.as_ref()).await?;
        let Some(dpop_key) = Self::generate_dpop_key(&metadata) else {
            return Err(Error::Authorize("none of the algorithms worked".into()));
        };
        let (code_challenge, verifier) = Self::generate_pkce();
        let state = generate_nonce();
        let state_data = InternalStateData {
            iss: metadata.issuer.clone(),
            dpop_key: dpop_key.clone(),
            verifier,
            app_state: options.state,
        };
        self.state_store
            .set(state.clone(), state_data)
            .await
            .map_err(|e| Error::StateStore(Box::new(e)))?;
        let login_hint = if identity.is_some() { Some(input.as_ref().into()) } else { None };
        let parameters = PushedAuthorizationRequestParameters {
            response_type: AuthorizationResponseType::Code,
            redirect_uri,
            state,
            scope: Some(options.scopes.iter().map(AsRef::as_ref).collect::<Vec<_>>().join(" ")),
            response_mode: None,
            code_challenge,
            code_challenge_method: AuthorizationCodeChallengeMethod::S256,
            login_hint,
            prompt: options.prompt.map(String::from),
        };
        if metadata.pushed_authorization_request_endpoint.is_some() {
            let server = self.server_factory.build_from_metadata(dpop_key, metadata.clone())?;
            let par_response = server
                .request::<OAuthPusehedAuthorizationRequestResponse>(
                    OAuthRequest::PushedAuthorizationRequest(parameters),
                )
                .await?;

            #[derive(Serialize)]
            struct Parameters {
                client_id: String,
                request_uri: String,
            }
            Ok(metadata.authorization_endpoint
                + "?"
                + &serde_html_form::to_string(Parameters {
                    client_id: self.client_metadata.client_id.clone(),
                    request_uri: par_response.request_uri,
                })
                .unwrap())
        } else if metadata.require_pushed_authorization_requests == Some(true) {
            Err(Error::Authorize("server requires PAR but no endpoint is available".into()))
        } else {
            // now "the use of PAR is *mandatory* for all clients"
            // https://github.com/bluesky-social/proposals/tree/main/0004-oauth#framework
            Err(Error::Authorize("server does not support PAR, which atproto requires".into()))
        }
    }
    /// Handle the callback from the authorization server.
    ///
    /// This method will exchange the authorization code for an access token and store the session,
    /// and return the [`OAuthSession`] and the application state.
    ///
    /// If [`authorize`](Self::authorize) was called with a `redirect_uri` other than the first
    /// one of the client metadata, pass the same URI in [`CallbackOptions::redirect_uri`].
    pub async fn callback(
        &self,
        params: CallbackParams,
        options: CallbackOptions,
    ) -> Result<(OAuthSession<T, D, H, S1>, Option<String>)> {
        // The token request must use the `redirect_uri` of the authorization request: the one in
        // the options, or else the first one of the client metadata, as in `authorize`.
        let Some(redirect_uri) =
            options.redirect_uri.or_else(|| self.client_metadata.redirect_uris.first().cloned())
        else {
            return Err(Error::Callback("no `redirect_uri` in the client metadata".into()));
        };
        let Some(state_key) = params.state else {
            return Err(Error::Callback("missing `state` parameter".into()));
        };

        let Some(state) =
            self.state_store.get(&state_key).await.map_err(|e| Error::StateStore(Box::new(e)))?
        else {
            return Err(Error::Callback(format!("unknown authorization state: {state_key}")));
        };
        // Prevent any kind of replay
        self.state_store.del(&state_key).await.map_err(|e| Error::StateStore(Box::new(e)))?;

        let metadata = self.resolver.get_authorization_server_metadata(&state.iss).await?;
        // https://datatracker.ietf.org/doc/html/rfc9207#section-2.4
        if let Some(iss) = params.iss {
            if iss != metadata.issuer {
                return Err(Error::Callback(format!(
                    "issuer mismatch: expected {}, got {iss}",
                    metadata.issuer
                )));
            }
        } else if metadata.authorization_response_iss_parameter_supported == Some(true) {
            return Err(Error::Callback("missing `iss` parameter".into()));
        }
        let server =
            self.server_factory.build_from_metadata(state.dpop_key.clone(), metadata.clone())?;
        let token_set =
            server.exchange_code(&params.code, &state.verifier, Some(&redirect_uri)).await?;
        let sub = token_set.sub.clone();
        self.session_registry
            .set(sub.clone(), Session { dpop_key: state.dpop_key.clone(), token_set })
            .await
            .map_err(|e| Error::SessionStore(Box::new(e)))?;
        Ok((self.create_session(server, &sub).await?, state.app_state))
    }
    /// Load a stored session by giving the subject DID.
    ///
    /// This method will return the [`OAuthSession`] if it exists.
    pub async fn restore(&self, sub: &Did) -> Result<OAuthSession<T, D, H, S1>> {
        // let session_handle = self.session_registry.get(sub).await?;
        // let session = session_handle.read().await.session();
        let session = self.session_registry.get(sub, false).await?;
        self.create_session(
            self.server_factory.build_from_issuer(session.dpop_key, &session.token_set.iss).await?,
            sub,
        )
        .await
    }
    /// Revoke a session by giving the subject DID.
    pub async fn revoke(&self, sub: &Did) -> Result<()> {
        let session = self.session_registry.get(sub, false).await?;
        let server_agent =
            self.server_factory.build_from_issuer(session.dpop_key, &session.token_set.iss).await?;
        server_agent.revoke(&session.token_set.access_token).await?;
        self.session_registry.del(sub).await.map_err(|e| Error::SessionStore(Box::new(e)))
    }
    async fn create_session(
        &self,
        server: OAuthServerAgent<T, D, H>,
        sub: &Did,
    ) -> Result<OAuthSession<T, D, H, S1>> {
        Ok(OAuthSession::new(
            server.server_metadata.clone(),
            sub.clone(),
            Arc::clone(&self.http_client),
            Arc::clone(&self.session_registry),
        )
        .await?)
    }
    fn generate_dpop_key(metadata: &OAuthAuthorizationServerMetadata) -> Option<Key> {
        let mut algs =
            metadata.dpop_signing_alg_values_supported.clone().unwrap_or(vec![FALLBACK_ALG.into()]);
        algs.sort_by(compare_algos);
        generate_key(&algs)
    }
    fn generate_pkce() -> (String, String) {
        // https://datatracker.ietf.org/doc/html/rfc7636#section-4.1
        let verifier = [generate_nonce(), generate_nonce()].join("");
        (URL_SAFE_NO_PAD.encode(Sha256::digest(&verifier)), verifier)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{session::MemorySessionStore, state::MemoryStateStore};
    use crate::tests::{
        MockDidResolver, NoopHandleResolver, client_metadata, dpop_key, oauth_resolver,
        protected_resource_metadata, server_metadata,
    };
    use atrium_common::store::Store;
    use atrium_xrpc::http::{Request, Response, StatusCode, header::CONTENT_TYPE};
    use std::sync::Mutex;

    // Serves the metadata of a PDS (aud.example.com) and of its authorization server
    // (iss.example.com). The server has no PAR endpoint, and it rejects every token request
    // after recording its body.
    #[derive(Default)]
    struct MockHttpClient {
        token_requests: Mutex<Vec<Vec<u8>>>,
    }

    impl HttpClient for MockHttpClient {
        async fn send_http(
            &self,
            request: Request<Vec<u8>>,
        ) -> core::result::Result<
            Response<Vec<u8>>,
            Box<dyn std::error::Error + Send + Sync + 'static>,
        > {
            let (status, body) = match (request.uri().host(), request.uri().path()) {
                (Some("aud.example.com"), "/.well-known/oauth-protected-resource") => {
                    (StatusCode::OK, serde_json::to_vec(&protected_resource_metadata())?)
                }
                (Some("iss.example.com"), "/.well-known/oauth-authorization-server") => {
                    (StatusCode::OK, serde_json::to_vec(&server_metadata())?)
                }
                (Some("iss.example.com"), "/token") => {
                    self.token_requests
                        .lock()
                        .expect("lock should not be poisoned")
                        .push(request.body().clone());
                    (
                        StatusCode::BAD_REQUEST,
                        serde_json::to_vec(&serde_json::json!({ "error": "invalid_grant" }))?,
                    )
                }
                _ => (StatusCode::NOT_FOUND, Vec::new()),
            };
            Ok(Response::builder()
                .status(status)
                .header(CONTENT_TYPE, "application/json")
                .body(body)?)
        }
    }

    type TestOAuthClient = OAuthClient<
        MemoryStateStore,
        MemorySessionStore,
        MockDidResolver,
        NoopHandleResolver,
        MockHttpClient,
    >;

    fn oauth_client() -> TestOAuthClient {
        let http_client = Arc::new(MockHttpClient::default());
        let client_metadata = client_metadata();
        let resolver = Arc::new(oauth_resolver(Arc::clone(&http_client)));
        let server_factory = Arc::new(OAuthServerFactory::new(
            client_metadata.clone(),
            Arc::clone(&resolver),
            Arc::clone(&http_client),
            None,
        ));
        let session_registry = Arc::new(SessionRegistry::new(
            MemorySessionStore::default(),
            Arc::clone(&server_factory),
        ));
        OAuthClient {
            client_metadata,
            keyset: None,
            resolver,
            server_factory,
            state_store: MemoryStateStore::default(),
            session_registry,
            http_client,
        }
    }

    // Stores an authorization state for iss.example.com, and returns the parameters that the
    // authorization server would redirect back with.
    async fn prepare_callback(client: &TestOAuthClient, state_key: &str) -> CallbackParams {
        let state_data = InternalStateData {
            iss: String::from("https://iss.example.com"),
            dpop_key: dpop_key(),
            verifier: String::from("verifier"),
            app_state: None,
        };
        client.state_store.set(state_key.into(), state_data).await.expect("set should succeed");
        CallbackParams {
            code: String::from("code"),
            state: Some(state_key.into()),
            iss: Some(String::from("https://iss.example.com")),
        }
    }

    // Runs a callback, and returns the `redirect_uri` sent in its token request.
    async fn token_request_redirect_uri(options: CallbackOptions) -> String {
        let client = oauth_client();
        let params = prepare_callback(&client, "state").await;
        assert!(client.callback(params, options).await.is_err(), "callback should fail");
        let token_requests =
            client.http_client.token_requests.lock().expect("lock should not be poisoned");
        let [body] = token_requests.as_slice() else {
            panic!("expected one token request, got {}", token_requests.len());
        };
        let form: Vec<(String, String)> =
            serde_html_form::from_bytes(body).expect("body should be a form");
        form.into_iter()
            .find_map(|(key, value)| (key == "redirect_uri").then_some(value))
            .expect("token request should have a redirect_uri")
    }

    #[tokio::test]
    async fn authorize_without_par_endpoint() {
        let client = oauth_client();
        let err = client
            .authorize("https://aud.example.com", AuthorizeOptions::default())
            .await
            .expect_err("authorize should fail");
        assert!(matches!(err, Error::Authorize(_)), "unexpected error: {err:?}");
    }

    #[tokio::test]
    async fn callback_sends_first_redirect_uri_by_default() {
        let redirect_uri = token_request_redirect_uri(CallbackOptions::default()).await;
        assert_eq!(redirect_uri, "http://127.0.0.1/");
    }

    #[tokio::test]
    async fn callback_sends_given_redirect_uri() {
        let options = CallbackOptions { redirect_uri: Some(String::from("http://[::1]/")) };
        assert_eq!(token_request_redirect_uri(options).await, "http://[::1]/");
    }

    #[tokio::test]
    async fn callback_with_rejected_code() {
        let client = oauth_client();
        let state_key = String::from("state");
        let params = prepare_callback(&client, &state_key).await;
        let Err(err) = client.callback(params, CallbackOptions::default()).await else {
            panic!("callback should fail");
        };
        assert!(
            matches!(
                err,
                Error::ServerAgent(crate::server_agent::Error::HttpStatusWithBody(status, _))
                    if status == StatusCode::BAD_REQUEST
            ),
            "unexpected error: {err:?}"
        );
        // The state is used up, so the callback can't be replayed.
        assert_eq!(client.state_store.get(&state_key).await.expect("get should succeed"), None);
    }
}
