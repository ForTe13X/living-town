-- Identical ordinary local mod in both arms. No input or capture-agent calls.
local wrote=false
local function escape(value)
    return '"'..tostring(value):gsub('\\','\\\\'):gsub('"','\\"'):gsub('\r','\\r'):gsub('\n','\\n'):gsub('\t','\\t')..'"'
end
local function probe()
    if wrote then return end
    wrote=true
    local rows={}
    local function measure(key,fn)
        local ok,value=pcall(fn)
        if ok then
            rows[#rows+1]='{"key":'..escape(key)..',"status":"ok","value":'..escape(value)..'}'
        else
            rows[#rows+1]='{"key":'..escape(key)..',"status":"unavailable","error":'..escape(value)..'}'
        end
    end
    measure('core.version',function() return getCore():getVersion() end)
    measure('core.bullet_version',function() return getCore():getBulletVersion() end)
    measure('scripts.items',function() return getScriptManager():getAllItems():size() end)
    measure('scripts.legacy_recipes',function() return getScriptManager():getAllRecipes():size() end)
    measure('scripts.craft_recipes',function() return getScriptManager():getAllCraftRecipes():size() end)
    measure('apple.definition_name',function() return getScriptManager():getItem('Base.Apple'):getDisplayName() end)
    measure('apple.definition_weight',function() return getScriptManager():getItem('Base.Apple'):getActualWeight() end)
    measure('container.constructor_capacity',function() return ItemContainer.new():getCapacity() end)
    measure('container.capped_capacity',function() local c=ItemContainer.new();c:setCapacity(5000);return c:getCapacity() end)
    measure('container.effective_capacity',function() local c=ItemContainer.new();c:setCapacity(45);return c:getEffectiveCapacity(nil) end)
    measure('container.cent_positive',function() return ItemContainer.floatingPointCorrection(1.005) end)
    measure('container.cent_negative',function() return ItemContainer.floatingPointCorrection(-1.005) end)
    measure('stats.thirst_trace',function()
        local stats=Stats.new()
        stats:set(CharacterStat.THIRST,0.7)
        local a=stats:get(CharacterStat.THIRST)
        stats:remove(CharacterStat.THIRST,0.1)
        local b=stats:get(CharacterStat.THIRST)
        stats:add(CharacterStat.THIRST,10)
        return tostring(a)..','..tostring(b)..','..tostring(stats:get(CharacterStat.THIRST))
    end)
    local writer=getFileWriter('observation-probe.jsonl',true,false)
    for _,row in ipairs(rows) do
        if writer then writer:write(row..'\n') end
        print('OBSERVATION_PROBE_ROW '..row)
    end
    if writer then writer:close() end
    print('OBSERVATION_PROBE writer_available '..tostring(writer~=nil))
    print('OBSERVATION_PROBE completed '..tostring(#rows)..' ordinary-mod queries')
end
Events.OnMainMenuEnter.Add(probe)
