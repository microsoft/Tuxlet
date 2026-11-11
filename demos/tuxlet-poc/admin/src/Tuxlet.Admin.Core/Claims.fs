namespace Tuxlet.Admin

open System

/// Identity facts from a token whose signature, issuer, audience, and lifetime were already verified.
type VerifiedClaims =
    {
        /// Entra object ID (`oid`) of the signed-in principal.
        ObjectId: string
        /// Entra tenant ID (`tid`) that issued the token.
        TenantId: string
        /// Space-delimited delegated scopes (`scp`); null or empty when the token has none.
        Scope: string
    }

[<RequireQualifiedAccess>]
module VerifiedClaims =
    /// The delegated scope that proves a token acts for a signed-in user.
    [<Literal>]
    let DelegatedScope = "user_impersonation"

    let private sameText (left: string) (right: string) =
        String.Equals(left, right, StringComparison.OrdinalIgnoreCase)

    let hasObjectId (claims: VerifiedClaims) : bool =
        match Guid.TryParse claims.ObjectId with
        | true, _ -> true
        | false, _ -> false

    let isFromTenant (tenantId: string) (claims: VerifiedClaims) : bool = sameText claims.TenantId tenantId

    let hasDelegatedScope (claims: VerifiedClaims) : bool =
        not (String.IsNullOrWhiteSpace claims.Scope)
        && (claims.Scope.Split(' ', StringSplitOptions.RemoveEmptyEntries)
            |> Array.contains DelegatedScope)
