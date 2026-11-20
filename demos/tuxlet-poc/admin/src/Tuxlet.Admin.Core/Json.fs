namespace Tuxlet.Admin

open System.Text.Json

/// Small, total helpers for reading Azure JSON without exceptions.
module internal Json =
    /// Parses text into a detached root element, or None when the text is not JSON.
    let tryParse (text: string) : JsonElement option =
        if isNull text then
            None
        else
            try
                use document = JsonDocument.Parse text
                Some(document.RootElement.Clone())
            with :? JsonException ->
                None

    let tryProperty (name: string) (element: JsonElement) : JsonElement option =
        if element.ValueKind = JsonValueKind.Object then
            match element.TryGetProperty name with
            | true, value -> Some value
            | false, _ -> None
        else
            None

    /// Follows property names through nested objects.
    let tryPath (names: string list) (element: JsonElement) : JsonElement option =
        names
        |> List.fold (fun current name -> current |> Option.bind (tryProperty name)) (Some element)

    let tryString (element: JsonElement) : string option =
        if element.ValueKind = JsonValueKind.String then
            Some(element.GetString())
        else
            None

    let tryInt (element: JsonElement) : int option =
        match element.ValueKind with
        | JsonValueKind.Number ->
            match element.TryGetInt32() with
            | true, value -> Some value
            | false, _ -> None
        | _ -> None

    /// A present, non-empty string property.
    let tryText (name: string) (element: JsonElement) : string option =
        tryProperty name element
        |> Option.bind tryString
        |> Option.filter (fun text -> text.Length > 0)
