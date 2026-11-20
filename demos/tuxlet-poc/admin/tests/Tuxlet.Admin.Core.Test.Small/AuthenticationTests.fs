module Tuxlet.Admin.Core.Test.Small.AuthenticationTests

open System
open Xunit
open Tuxlet.Admin
open Tuxlet.Admin.Core.Test.Small.Fixtures

let private verified objectId tenantId scope =
    TokenVerificationResult.Success(claims objectId tenantId scope)

let private authenticate (results: (string * TokenVerificationResult) list) (bearer: string) =
    task {
        let verifier = FakeTokenVerifier results
        let authenticator = ApiAuthenticator(deployment, verifier)
        let! outcome = authenticator.AuthenticateAsync(bearer, cancel ())
        return outcome, verifier
    }

let private denialOf (outcome: AuthenticationOutcome) =
    Assert.False outcome.IsAuthenticated
    Assert.Null outcome.Caller
    outcome.Denial.StatusCode, outcome.Denial.Reason

[<Fact>]
let ``A delegated user token identifies the caller by object ID`` () =
    task {
        let! outcome, verifier =
            authenticate [ "api", verified (string user) tenant "openid user_impersonation" ] "api"

        Assert.True outcome.IsAuthenticated
        Assert.Null outcome.Denial
        Assert.Equal(user, outcome.Caller.ObjectId)
        Assert.Equal("44444444-4444-4444-4444-444444444444", outcome.Caller.PrincipalId)
        Assert.Equal<string list>([ "api" ], verifier.Calls)
    }

[<Fact>]
let ``The principal ID is the lowercase hyphenated object ID`` () =
    task {
        let! outcome, _ =
            authenticate
                [ "api", verified "{ABCDEF01-2345-6789-ABCD-EF0123456789}" (tenant.ToUpperInvariant()) "user_impersonation" ]
                "api"

        Assert.True outcome.IsAuthenticated
        Assert.Equal("abcdef01-2345-6789-abcd-ef0123456789", outcome.Caller.PrincipalId)
    }

[<Theory>]
[<InlineData(null)>]
[<InlineData("")>]
[<InlineData("   ")>]
let ``A missing bearer token is refused without verification`` (bearer: string) =
    task {
        let! outcome, verifier = authenticate [] bearer

        Assert.Equal((401, "missing-bearer-token"), denialOf outcome)
        Assert.Empty verifier.Calls
    }

[<Fact>]
let ``Rejected tokens are refused`` () =
    task {
        let! outcome, _ = authenticate [] "forged"

        Assert.Equal((401, "invalid-api-token"), denialOf outcome)
        Assert.Equal("Invalid API token.", outcome.Denial.Message)
    }

[<Fact>]
let ``Unavailable signing keys fail closed`` () =
    task {
        let! outcome, _ = authenticate [ "api", TokenVerificationResult.KeysUnavailable ] "api"

        Assert.Equal((503, "signing-keys-unavailable"), denialOf outcome)
    }

[<Theory>]
[<InlineData(null)>]
[<InlineData("")>]
[<InlineData("not-a-guid")>]
[<InlineData("00000000-0000-0000-0000-000000000000")>]
let ``Tokens without a usable object ID are refused`` (objectId: string) =
    task {
        let! outcome, _ = authenticate [ "api", verified objectId tenant "user_impersonation" ] "api"

        Assert.Equal((401, "invalid-api-token"), denialOf outcome)
    }

[<Fact>]
let ``Tokens from another tenant are refused`` () =
    task {
        let! outcome, _ =
            authenticate [ "api", verified (string user) "99999999-9999-9999-9999-999999999999" "user_impersonation" ] "api"

        Assert.Equal((401, "invalid-api-token"), denialOf outcome)
    }

[<Theory>]
[<InlineData(null)>]
[<InlineData("")>]
[<InlineData("openid")>]
[<InlineData("user_impersonation_extra")>]
[<InlineData("User_Impersonation")>]
let ``Tokens without the delegated scope are forbidden`` (scope: string) =
    task {
        let! outcome, _ = authenticate [ "api", verified (string user) tenant scope ] "api"

        Assert.Equal((403, "missing-delegated-scope"), denialOf outcome)
    }

[<Fact>]
let ``Denial text never echoes the token`` () =
    for failure in [ MissingBearerToken; InvalidApiToken; SigningKeysUnavailable; MissingDelegatedScope ] do
        let denial = AuthenticationFailure.toDenial failure
        Assert.Equal(AuthenticationFailure.statusCode failure, denial.StatusCode)
        Assert.False(String.IsNullOrWhiteSpace denial.Message)
        Assert.DoesNotContain("forged", denial.Message)