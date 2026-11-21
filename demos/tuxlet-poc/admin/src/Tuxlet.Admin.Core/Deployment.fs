namespace Tuxlet.Admin

open System

/// The single Azure deployment this service administers.
type Deployment =
    {
        /// Entra tenant that issues every accepted token.
        TenantId: string
        /// The subscription whose Tuxlet resources the service reads and maintains.
        SubscriptionId: string
        /// Application (client) ID that the delegated API token must target.
        ApiAudience: string
        /// Value of the TuxletDeployment tag on this deployment's resource groups; also the shared network group's name.
        Name: string
        /// Bootstrap resource group whose tags hold administrator policy.
        PolicyResourceGroup: string
    }

[<RequireQualifiedAccess>]
module ResourceNames =
    let private isGroupCharacter (character: char) =
        Char.IsLetterOrDigit character
        || character = '-'
        || character = '_'
        || character = '.'
        || character = '('
        || character = ')'

    /// Azure resource group names: 1-90 letters, digits, '-', '_', '.', '(' or ')', not ending in '.'.
    let isValidResourceGroup (name: string) : bool =
        not (String.IsNullOrEmpty name)
        && name.Length <= 90
        && not (name.EndsWith '.')
        && Seq.forall isGroupCharacter name

    /// VM names as the CLI accepts them: 1-63 ASCII characters, starting with a letter or digit,
    /// followed by letters, digits, '-' or '_'.
    let isValidVmName (name: string) : bool =
        not (String.IsNullOrEmpty name)
        && name.Length <= 63
        && Char.IsAsciiLetterOrDigit name[0]
        && name |> Seq.forall (fun character -> Char.IsAsciiLetterOrDigit character || character = '-' || character = '_')

    /// Azure compares resource group and VM names without regard to case.
    let same (left: string) (right: string) : bool =
        String.Equals(left, right, StringComparison.OrdinalIgnoreCase)
