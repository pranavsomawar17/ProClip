-- ProClip permanent pinned snippets menu for Elephant / Walker
-- Install to: ~/.config/elephant/menus/proclip_pinned.lua
-- Requires: elephant-menus provider & json.lua in ~/.config/elephant/utils/json.lua

local json = dofile(os.getenv("HOME") .. "/.config/elephant/utils/json.lua")
local proclip = os.getenv("HOME") .. "/.local/bin/proclip"

Name = "proclip_pinned"
NamePretty = "Pinned"
Icon = "bookmark-new"
Cache = false
HideNamePrettyPrefix = true
Action = proclip .. " copy %VALUE%"

Actions = {
    copy = proclip .. " copy %VALUE%",
    unpin = proclip .. " unpin %VALUE%",
    delete = proclip .. " delete %VALUE%",
}

function GetEntries()
    local handle = io.popen(proclip .. " permanent --limit 100 --full --format json")
    if not handle then
        return {}
    end
    local output = handle:read("*a")
    handle:close()

    if not output or output == "" then
        return {}
    end

    local ok, items = pcall(json.decode, output)
    if not ok or type(items) ~= "table" then
        return {}
    end

    local entries = {}
    for _, item in ipairs(items) do
        local entry = {
            Text = item.preview or "",
            Subtext = "📌 Pinned",
            Value = tostring(item.id),
        }

        if (item.kind == "image" or item.kind == "gif") and item.blob_path then
            entry.Preview = item.blob_path
            entry.PreviewType = "file"
            if item.thumb_path then
                entry.Icon = item.thumb_path
            else
                entry.Icon = "image-x-generic"
            end
        else
            entry.Preview = item.text_content or item.preview or ""
            entry.PreviewType = "text"
        end

        table.insert(entries, entry)
    end

    return entries
end
