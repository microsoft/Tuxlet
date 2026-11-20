namespace Tuxlet.Admin

open System
open System.Text.RegularExpressions

/// Azure Resource Manager paths this service requests. Every path is relative to the management host.
[<RequireQualifiedAccess>]
module ArmPaths =
    [<Literal>]
    let Host = "management.azure.com"

    [<Literal>]
    let ResourceGroupsApiVersion = "2021-04-01"

    [<Literal>]
    let ComputeApiVersion = "2024-07-01"

    let private segment (value: string) = Uri.EscapeDataString value

    let private subscription (deployment: Deployment) =
        "/subscriptions/" + segment deployment.SubscriptionId

    let policyGroup (deployment: Deployment) : string =
        $"{subscription deployment}/resourcegroups/{segment deployment.PolicyResourceGroup}?api-version={ResourceGroupsApiVersion}"

    /// Resource groups tagged for the deployment. Azure's filter narrows the listing; callers re-check tags.
    let tuxletGroups (deployment: Deployment) : string =
        let quoted = deployment.Name.Replace("'", "''")
        let filter = $"tagName eq '{Tags.Deployment}' and tagValue eq '{quoted}'"

        $"{subscription deployment}/resourcegroups?api-version={ResourceGroupsApiVersion}&$filter={Uri.EscapeDataString filter}"

    let virtualMachines (deployment: Deployment) (resourceGroup: string) : string =
        $"{subscription deployment}/resourceGroups/{segment resourceGroup}/providers/Microsoft.Compute/virtualMachines?api-version={ComputeApiVersion}"

    /// Accepts only an https continuation link on the management host's default port and returns its
    /// path and query, so a response can never redirect the service's credential elsewhere.
    let tryNextLink (link: string) : string option =
        match Uri.TryCreate(link, UriKind.Absolute) with
        | true, uri when
            uri.Scheme = Uri.UriSchemeHttps
            && String.Equals(uri.Host, Host, StringComparison.OrdinalIgnoreCase)
            && uri.IsDefaultPort
            && String.IsNullOrEmpty uri.UserInfo
            && uri.PathAndQuery.StartsWith '/'
            && not (uri.PathAndQuery.StartsWith "//")
            ->
            Some uri.PathAndQuery
        | _ -> None

    let private vmId =
        Regex(
            @"\A/subscriptions/(?<subscription>[0-9a-f-]{36})/resourceGroups/(?<group>[-a-z0-9_.()]{1,90})/providers/Microsoft\.Compute/virtualMachines/[-a-z0-9_.]{1,64}\z",
            RegexOptions.IgnoreCase ||| RegexOptions.CultureInvariant,
            TimeSpan.FromSeconds 1.0
        )

    /// The VM's resource path when its ID is a plain VM in this subscription and the expected group.
    let tryVirtualMachine (deployment: Deployment) (resourceGroup: string) (id: string) : string option =
        if isNull id then
            None
        else
            let found = vmId.Match id

            if
                found.Success
                && ResourceNames.same found.Groups["subscription"].Value deployment.SubscriptionId
                && ResourceNames.same found.Groups["group"].Value resourceGroup
            then
                Some id
            else
                None

    let instanceView (vmPath: string) : string =
        $"{vmPath}?api-version={ComputeApiVersion}&$expand=instanceView"

    let runCommand (vmPath: string) (name: string) : string =
        $"{vmPath}/runCommands/{name}?api-version={ComputeApiVersion}"

    let runCommandStatus (vmPath: string) (name: string) : string =
        $"{runCommand vmPath name}&$expand=instanceView"
