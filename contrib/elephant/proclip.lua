-- ProClip custom menu for Elephant / Walker
-- Install to: ~/.config/elephant/menus/proclip.lua
-- Requires: elephant-menus provider & json.lua in ~/.config/elephant/utils/json.lua

local json = dofile(os.getenv("HOME") .. "/.config/elephant/utils/json.lua")
local proclip = os.getenv("HOME") .. "/.local/bin/proclip"

Name = "proclip"
NamePretty = "Clipboard"
Icon = "edit-paste"
Cache = false
HideNamePrettyPrefix = true
Action = proclip .. " copy %VALUE%"

Actions = {
    copy = proclip .. " copy %VALUE%",
    pin = proclip .. " pin %VALUE%",
    unpin = proclip .. " unpin %VALUE%",
    delete = proclip .. " delete %VALUE%",
}

local function format_relative_time(last_used_ms)
    local now_s = os.time()
    local ts_s = math.floor((last_used_ms or 0) / 1000)
    local diff = math.max(0, now_s - ts_s)

    if diff < 60 then
        return diff == 1 and "1 second ago" or (diff .. " seconds ago")
    elseif diff < 3600 then
        local m = math.floor(diff / 60)
        return m == 1 and "1 minute ago" or (m .. " minutes ago")
    elseif diff < 86400 then
        local h = math.floor(diff / 3600)
        return h == 1 and "1 hour ago" or (h .. " hours ago")
    else
        local d = math.floor(diff / 86400)
        return d == 1 and "1 day ago" or (d .. " days ago")
    end
end

function GetEntries()
    local handle = io.popen(proclip .. " history --all --limit 100 --full --format json")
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
        return {
            {
                Text = "ProClip JSON parse error",
                Subtext = tostring(items),
                Value = "",
            },
        }
    end

    local entries = {}
    for _, item in ipairs(items) do
        local sub = format_relative_time(item.last_used_at)
        if item.is_pinned then
            sub = "📌 Pinned · " .. sub
        end

        local entry = {
            Text = item.preview or "",
            Subtext = sub,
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
