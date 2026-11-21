namespace Tuxlet.Admin

open System
open System.Collections.Generic
open System.Globalization
open System.Text.Json

/// Azure tags on one resource. Azure treats tag names case-insensitively, so lookups do too.
[<Sealed>]
type TagSet private (values: IReadOnlyDictionary<string, string>) =
    static let empty =
        TagSet(Dictionary<string, string>(StringComparer.OrdinalIgnoreCase))

    /// The tag's value, matching the name without regard to case.
    member _.TryFind(name: string) : string option =
        match values.TryGetValue name with
        | true, value -> Some value
        | false, _ -> None

    member _.Count = values.Count

    static member Empty = empty

    /// Builds a tag set; None when two names collide once case is ignored.
    static member TryCreate(pairs: (string * string) seq) : TagSet option =
        let values = Dictionary<string, string>(StringComparer.OrdinalIgnoreCase)

        if pairs |> Seq.forall (fun (name, value) -> values.TryAdd(name, value)) then
            Some(TagSet values)
        else
            None

[<RequireQualifiedAccess>]
module Tags =
    /// Marks every resource group that belongs to the deployment; its value is the deployment name.
    [<Literal>]
    let Deployment = "TuxletDeployment"

    /// Object ID of the user who owns a resource group.
    [<Literal>]
    let Owner = "TuxletOwner"

    /// Default number of VMs each user may have.
    [<Literal>]
    let VmLimit = "TuxletVmLimit"

    /// Hours between scheduled package index refreshes on running Linux VMs.
    [<Literal>]
    let AptUpdateHours = "TuxletAptUpdateHours"

    /// Per-user override of the VM limit: TuxletVmLimit-<object ID as a lowercase hyphenated GUID>.
    let vmLimitFor (principal: Guid) : string = VmLimit + "-" + principal.ToString "D"

    /// Reads the optional "tags" property of an Azure resource. Absent or null means no tags; anything
    /// other than an object of string values, or names that collide once case is ignored, is malformed.
    let read (resource: JsonElement) : TagSet option =
        match Json.tryProperty "tags" resource with
        | None -> Some TagSet.Empty
        | Some tags when tags.ValueKind = JsonValueKind.Null -> Some TagSet.Empty
        | Some tags when tags.ValueKind = JsonValueKind.Object ->
            let pairs =
                [ for property in tags.EnumerateObject() -> property.Name, Json.tryString property.Value ]

            if pairs |> List.forall (snd >> Option.isSome) then
                pairs |> Seq.map (fun (name, value) -> name, Option.get value) |> TagSet.TryCreate
            else
                None
        | Some _ -> None

    /// Parses a whole number written as ASCII digits only (no sign, spaces, or separators) within [minimum, maximum].
    let parseCount (minimum: int) (maximum: int) (text: string) : int option =
        if String.IsNullOrEmpty text || not (Seq.forall Char.IsAsciiDigit text) then
            None
        else
            let significant = text.TrimStart '0'

            if significant.Length > 9 then
                None
            else
                let value =
                    if significant.Length = 0 then
                        0
                    else
                        Int32.Parse(significant, NumberStyles.None, CultureInfo.InvariantCulture)

                if value >= minimum && value <= maximum then Some value else None
