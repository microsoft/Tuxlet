namespace Tuxlet.Admin

open System
open System.Threading
open System.Threading.Tasks

/// A refusal in a host-friendly shape: HTTP status, client-safe text, and a log label.
[<Sealed; AllowNullLiteral>]
type ApiDenial(statusCode: int, message: string, reason: string) =
    member _.StatusCode = statusCode
    member _.Message = message
    member _.Reason = reason

    /// A fail-closed refusal because policy or inventory could not be trusted.
    static member Unavailable(message: string, reason: string) = ApiDenial(503, message, reason)

/// The signed-in user behind a verified delegated API token.
[<Sealed; AllowNullLiteral>]
type Caller(objectId: Guid) =
    member _.ObjectId = objectId

    /// Lowercase hyphenated object ID, the form used in tags and responses.
    member _.PrincipalId = objectId.ToString "D"

/// Either an authenticated caller or a denial, never both.
[<Sealed>]
type AuthenticationOutcome private (caller: Caller, denial: ApiDenial) =
    member _.IsAuthenticated = not (isNull caller)

    /// Set only when authenticated.
    member _.Caller = caller

    /// Set only when refused.
    member _.Denial = denial

    static member Authenticated(caller: Caller) = AuthenticationOutcome(caller, null)
    static member Denied(denial: ApiDenial) = AuthenticationOutcome(null, denial)

/// Every way a request's credentials can be refused.
type AuthenticationFailure =
    | MissingBearerToken
    | InvalidApiToken
    | SigningKeysUnavailable
    | MissingDelegatedScope

[<RequireQualifiedAccess>]
module AuthenticationFailure =
    let statusCode (failure: AuthenticationFailure) : int =
        match failure with
        | MissingBearerToken
        | InvalidApiToken -> 401
        | MissingDelegatedScope -> 403
        | SigningKeysUnavailable -> 503

    /// Client-safe text; it never echoes tokens or claims.
    let message (failure: AuthenticationFailure) : string =
        match failure with
        | MissingBearerToken -> "A delegated API token is required."
        | InvalidApiToken -> "Invalid API token."
        | SigningKeysUnavailable -> "Token signing keys are unavailable."
        | MissingDelegatedScope -> "The delegated user_impersonation scope is required."

    /// Stable, secret-free label for logs and tests.
    let reason (failure: AuthenticationFailure) : string =
        match failure with
        | MissingBearerToken -> "missing-bearer-token"
        | InvalidApiToken -> "invalid-api-token"
        | SigningKeysUnavailable -> "signing-keys-unavailable"
        | MissingDelegatedScope -> "missing-delegated-scope"

    let toDenial (failure: AuthenticationFailure) : ApiDenial =
        ApiDenial(statusCode failure, message failure, reason failure)

module internal Authentication =
    let private objectIdOf (claims: VerifiedClaims) : Guid option =
        match Guid.TryParse claims.ObjectId with
        | true, objectId when objectId <> Guid.Empty -> Some objectId
        | _ -> None

    /// Pins verified claims to the deployment's tenant, a well-formed user, and the delegated scope.
    let toCaller (deployment: Deployment) (result: TokenVerificationResult) : Result<Caller, AuthenticationFailure> =
        match result.Status with
        | TokenVerificationStatus.Verified ->
            let claims = result.Claims

            match objectIdOf claims with
            | Some objectId when VerifiedClaims.isFromTenant deployment.TenantId claims ->
                if VerifiedClaims.hasDelegatedScope claims then
                    Ok(Caller objectId)
                else
                    Error MissingDelegatedScope
            | _ -> Error InvalidApiToken
        | TokenVerificationStatus.SigningKeysUnavailable -> Error SigningKeysUnavailable
        | _ -> Error InvalidApiToken

/// Identifies the signed-in user from a delegated API token. The token's object ID is the caller's identity.
[<Sealed>]
type ApiAuthenticator(deployment: Deployment, verifier: ITokenVerifier) =
    member _.AuthenticateAsync(bearerToken: string, cancellationToken: CancellationToken) : Task<AuthenticationOutcome> =
        task {
            let! result =
                if String.IsNullOrWhiteSpace bearerToken then
                    Task.FromResult(Error MissingBearerToken)
                else
                    task {
                        let! verified = verifier.VerifyAsync(bearerToken, cancellationToken)
                        return Authentication.toCaller deployment verified
                    }

            return
                match result with
                | Ok caller -> AuthenticationOutcome.Authenticated caller
                | Error failure -> AuthenticationOutcome.Denied(AuthenticationFailure.toDenial failure)
        }
