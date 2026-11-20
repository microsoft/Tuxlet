namespace Tuxlet.Admin

open System.Threading
open System.Threading.Tasks

/// Outcome category of verifying a token's signature and standard claims.
type TokenVerificationStatus =
    | Verified = 0
    | Invalid = 1
    | SigningKeysUnavailable = 2

/// Result of verifying a token. Implemented as a class so any .NET host can construct it.
[<Sealed>]
type TokenVerificationResult private (status: TokenVerificationStatus, claims: VerifiedClaims) =
    member _.Status = status

    /// The verified claims; only meaningful when the status is Verified.
    member _.Claims = claims

    static member Success(claims: VerifiedClaims) =
        TokenVerificationResult(TokenVerificationStatus.Verified, claims)

    /// The token failed signature, issuer, audience, lifetime, or structure checks.
    static member Rejected =
        TokenVerificationResult(TokenVerificationStatus.Invalid, Unchecked.defaultof<VerifiedClaims>)

    /// The token could not be judged because the issuer's signing keys could not be loaded.
    static member KeysUnavailable =
        TokenVerificationResult(TokenVerificationStatus.SigningKeysUnavailable, Unchecked.defaultof<VerifiedClaims>)

/// Verifies delegated Entra API tokens issued for this service. Supplied by the host.
type ITokenVerifier =
    /// Checks signature, issuer, the service's own audience, and lifetime.
    abstract VerifyAsync: token: string * cancellationToken: CancellationToken -> Task<TokenVerificationResult>

/// One answer from Azure Resource Manager.
[<Sealed>]
type ArmResponse private (statusCode: int, body: string) =
    /// HTTP status, or 0 when Azure could not be reached or no management token could be obtained.
    member _.StatusCode = statusCode

    /// Response text; empty when there was no answer.
    member _.Body = body

    member _.IsSuccess = statusCode >= 200 && statusCode <= 299

    static member Of(statusCode: int, body: string) =
        ArmResponse(statusCode, (if isNull body then "" else body))

    static member Unreachable = ArmResponse(0, "")

/// Reads and writes Azure Resource Manager as this service's own identity. Supplied by the host.
type IArmGateway =
    /// GETs a management path such as "/subscriptions/...?api-version=...".
    abstract GetAsync: relativeUrl: string * cancellationToken: CancellationToken -> Task<ArmResponse>

    /// PUTs a JSON body to a management path.
    abstract PutAsync:
        relativeUrl: string * jsonBody: string * cancellationToken: CancellationToken -> Task<ArmResponse>
