-- Explicit fixture hosts; the reference functions are inserted verbatim before this file.
MoodleType = { UNHAPPY = "unhappy", DRUNK = "drunk" }
BodyPartType = { Hand_L = 0, ForeArm_R = 3, ToIndex = function(v) return v end, FromIndex = function(v) return v end }
CharacterStat = { THIRST = "thirst", POISON = "poison" }
CharacterTrait = { IRON_GUT = "iron_gut", WEAK_STOMACH = "weak_stomach" }
Fluid = { TaintedWater = "tainted" }
SyncPlayerStatsPacket = { Stat_Thirst = "thirst" }

local function pain(p)
    local moodles = { getMoodleLevel = function(_, key) return p[key] end }
    local body = { getBodyPart = function(_, index) return { getPain = function() return p.pains[index+1] end } end }
    local character = { getMoodles = function() return moodles end, getBodyDamage = function() return body end, getTimedActionTimeModifier = function() return p.temp_modifier end }
    local action = { character = character, ignoreHandsWounds = p.ignore_hands }
    return ISBaseTimedAction.adjustMaxTime(action, p.max_time)
end

local function duration(p)
    local action = { uses = p.uses, character = { isTimedActionInstant = function() return p.instant end } }
    return ISDrinkFromBottle.getDuration(action)
end

local function drink(p)
    local events = {}
    local thirst, poison, fluid = p.thirst, p.poison, p.fluid
    local function event(name) events[#events+1] = name end
    local stats = {
        isAboveMinimum = function() return thirst > 0 end,
        remove = function(_, key, value) thirst = hostFloat("addClamp", thirst, -hostFloat("narrow", value), 0, 1) end,
        get = function() return poison end,
        set = function(_, key, value) poison = hostFloat("clamp", value, 0, 100); event("set_poison") end
    }
    if p.stats_has_sickness then stats.getSickness = function() return p.sickness end end
    local inventory = { contains = function() return p.owned end }
    local fluids = {
        contains = function() return p.tainted end,
        getAmount = function() return fluid end,
        adjustAmount = function(_, amount) fluid = hostFloat("narrow", amount); event("adjust_fluid") end
    }
    local item = { getFluidContainer = function() return fluids end }
    local character = {
        getInventory = function() return inventory end,
        getStats = function() return stats end,
        getBodyDamage = function() return {} end,
        hasTrait = function(_, trait) return p[trait] end
    }
    syncPlayerStats = function() event("sync_thirst") end
    sendDamage = function() event("send_damage") end
    isServer = function() return p.server end
    local action = { uses = p.uses, item = item, character = character }
    local ok, error = pcall(ISDrinkFromBottle.drink, action, item, p.percentage)
    return { thirst = thirst, poison = poison, fluid = fluid, events = events, error = not ok and tostring(error) or nil }
end

return { pain = pain, duration = duration, drink = drink }
