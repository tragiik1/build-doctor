-- Mirrorbound bridge.
--
-- Starts Path of Building PoE2 through PoB's own HeadlessWrapper.lua (which
-- PoB's developers keep in step with each release) inside a sandbox, then
-- exposes a few functions to the Rust side. Nothing in this file computes a
-- game number: it loads builds, lets PoB calculate, and hands back what PoB
-- wrote.
--
-- Chunk arguments: absolute PoB src directory and runtime/lua directory,
-- both ending in a path separator.

local SRC, LIB = ...

---------------------------------------------------------------------------
-- Sandbox
---------------------------------------------------------------------------

-- Relative paths resolve against PoB's src directory, so the process working
-- directory never matters and is never changed.
local function resolve(path)
	if type(path) ~= "string" or path:match("^[/\\]") or path:match("^%a:[/\\]") then
		return path
	end
	return SRC .. path
end

-- PoB may read its own files. It may not write, delete, rename or execute
-- anything. Each blocked call fails the way the real call reports failure.
local rawOpen, rawLines, rawLoadfile = io.open, io.lines, loadfile
io.open = function(path, mode)
	mode = mode or "r"
	if not mode:match("^r") or mode:find("+", 1, true) then
		return nil, "mirrorbound: writing files is disabled"
	end
	return rawOpen(resolve(path), mode)
end
io.lines = function(path, ...)
	return rawLines(resolve(path), ...)
end
io.read = function() return nil end
io.popen = function() return nil, "mirrorbound: running programs is disabled" end
loadfile = function(path, ...)
	return rawLoadfile(resolve(path), ...)
end
dofile = function(path)
	return assert(loadfile(path))()
end
os.execute = function() return nil end
os.remove = function() return nil, "mirrorbound: deleting files is disabled" end
os.rename = function() return nil, "mirrorbound: renaming files is disabled" end
os.exit = function() error("mirrorbound: PoB tried to exit", 2) end
local rawInput, rawOutput = io.input, io.output
io.input = function(file)
	if file ~= nil then error("mirrorbound: io.input redirection is disabled", 2) end
	return rawInput()
end
io.output = function(file)
	if file ~= nil then error("mirrorbound: io.output redirection is disabled", 2) end
	return rawOutput()
end
package.loadlib = nil
-- No environment leaks into calculations. This also keeps PoB's ModCache on
-- (HeadlessWrapper disables it when CI is set), matching the desktop app.
os.getenv = function() return nil end

package.path = SRC .. "?.lua;" .. LIB .. "?.lua;" .. LIB .. "?/init.lua"
package.cpath = ""
arg = { }

-- PoB prints progress and warnings; keep the most recent lines for errors.
local LOG_LIMIT = 500
local log = { }
print = function(...)
	local parts = { }
	for i = 1, select("#", ...) do
		parts[i] = tostring((select(i, ...)))
	end
	log[#log + 1] = table.concat(parts, "\t")
	if #log > LOG_LIMIT then
		table.remove(log, 1)
	end
end

---------------------------------------------------------------------------
-- Start PoB
---------------------------------------------------------------------------

dofile("HeadlessWrapper.lua")

local function takePrompt()
	local msg = launch and launch.promptMsg
	if msg then
		launch.promptMsg = nil
		return (msg:gsub("%^x%x%x%x%x%x%x", ""):gsub("%^%d", ""))
	end
end

if not build then
	error("PoB did not reach the build screen: " .. (takePrompt() or "no error message"), 0)
end

-- PoB enters developer mode when run from a repository copy (its manifest
-- has no branch/platform), which the installed desktop app never does. Dev
-- mode changes no calculation, but it auto-saves a temp build file whenever a
-- build is replaced. Match the app.
launch.devMode = false

-- Start-up leaves a lot of PoB's data parsing behind as garbage. Collect it
-- now, so every engine starts small and peak memory stays down.
collectgarbage("collect")

-- PoB reports some load problems (for example an unknown passive tree
-- version) only as a popup. Record popups instead of opening them, so a build
-- PoB could not load properly is an error rather than a set of wrong numbers.
local popups = { }
local function recordPopup(_, title, msg)
	popups[#popups + 1] = tostring(title) .. ": " .. tostring(msg):gsub("\n+", " ")
end
main.OpenMessagePopup = recordPopup
main.OpenConfirmPopup = recordPopup

---------------------------------------------------------------------------
-- API used by the Rust side
---------------------------------------------------------------------------

local MAX_PASSES = 8

local function frame()
	runCallback("OnFrame")
	local prompt = takePrompt()
	if prompt then
		error(prompt, 0)
	end
end

-- Recalculates until PoB's saved output stops changing, then returns that
-- output and the number of passes it took. PoB can need more than one pass
-- after a load (for example when the character level is derived from the
-- tree), so a single recalculation is not trusted. If the output never
-- stabilises, returns nil plus the last two outputs so the caller can show
-- what kept changing.
function bd_settle()
	local previous
	for pass = 1, MAX_PASSES do
		build.buildFlag = true
		frame()
		local saved = build:SaveDB("mirrorbound")
		if not saved then
			error(takePrompt() or "PoB could not serialise the build", 0)
		end
		if saved == previous then
			return saved, pass
		end
		if pass == MAX_PASSES then
			return nil, pass, previous, saved
		end
		previous = saved
	end
end

local loadedXml -- PoB's settled output for the loaded build, unmodified

-- What-ifs leave PoB's outputs describing the what-if. Anything that reads
-- PoB's state afterwards first recalculates the original build and checks
-- that PoB's output is byte-identical to the original, so a what-if can never
-- leak into later numbers.
local dirty = false

-- PoB keeps allocated nodes in hash tables, so after a tree what-if is
-- undone the same nodes can be written in a different order (in every
-- "…nodes" list, e.g. nodes, intNodes, and in the tree URL that encodes them). The canonical form sorts node lists
-- and drops tree URLs; everything else, every stat included, must match
-- character for character.
--
-- PoB also writes config inputs in Lua hash-table order (ConfigTab:Save
-- iterates `pairs(configSet.input)`), and a what-if that adds a key (Custom
-- Modifiers) can reorder that table for good; the attributes of each element
-- come out in pairs() order too. Neither order means anything, so each
-- <ConfigSet> is compared as its sorted set of elements, each with its
-- attributes in name order. An element can span lines (Custom Modifiers
-- holds one modifier per line); every name and value must still match.
local function sortAttributes(element)
	local name, attrs, close = element:match("^<([%w_]+)(%s.-)(/?>)$")
	if not attrs then
		return element
	end
	local list = { }
	for key, value in attrs:gmatch('([%w_:]+)="([^"]*)"') do
		list[#list + 1] = key .. '="' .. value .. '"'
	end
	table.sort(list)
	return "<" .. name .. " " .. table.concat(list, " ") .. close
end

local function sortConfigSets(xml)
	return (xml:gsub("(<ConfigSet[^>]*>)(.-)(</ConfigSet>)", function(open, inner, close)
		local elements = { }
		for element in inner:gmatch("<[%w_]+%s.-/>") do
			elements[#elements + 1] = sortAttributes(element)
		end
		table.sort(elements)
		return open .. "\n" .. table.concat(elements, "\n") .. "\n" .. close
	end))
end

local function canonical(xml)
	xml = sortConfigSets(xml)
	xml = xml:gsub('(%a*[Nn]odes)="([%d,]*)"', function(name, list)
		local ids = { }
		for id in list:gmatch("%d+") do ids[#ids + 1] = tonumber(id) end
		table.sort(ids)
		return name .. '="' .. table.concat(ids, ",") .. '"'
	end)
	return (xml:gsub("https://www%.pathofexile%.com/passive%-skill%-tree/[%w%-_=]*", "<tree url>"))
end

-- Set while the only changes since the last check are screens, which put
-- everything back field by field: further screens can then skip the check,
-- and the next other call (or the end of a pool job) makes it.
local screensOnly = false

local function ensureOriginal()
	if not dirty then
		return
	end
	-- One pass first: when it reproduces the original exactly, the build is
	-- back in a state already known to be settled (recalculating it gives
	-- the same output), so a confirming pass would only repeat it. Anything
	-- else gets the full settle and the comparison below.
	build.buildFlag = true
	frame()
	local restored = build:SaveDB("mirrorbound")
	if restored ~= loadedXml and canonical(restored or "") ~= canonical(loadedXml or "") then
		restored = bd_settle()
	end
	if restored ~= loadedXml and canonical(restored or "") ~= canonical(loadedXml or "") then
		local a, b = { }, { }
		for line in canonical(loadedXml or ""):gmatch("[^\n]+") do a[#a + 1] = line end
		for line in canonical(restored or ""):gmatch("[^\n]+") do b[#b + 1] = line end
		-- Name what moved in words a player can read: "AverageHit 45.1 -> 0".
		local diffs = { }
		for i = 1, math.max(#a, #b) do
			if a[i] ~= b[i] and #diffs < 3 then
				local stat, before = (a[i] or ""):match('stat="([^"]+)" value="([^"]*)"')
				local _, after = (b[i] or ""):match('stat="([^"]+)" value="([^"]*)"')
				if stat then
					local short = function(v)
						local n = tonumber(v)
						return n and string.format("%.4g", n) or (v or "none")
					end
					diffs[#diffs + 1] = stat .. " " .. short(before) .. " -> " .. short(after)
				elseif #diffs == 0 then
					diffs[#diffs + 1] = "the build's settings"
				end
			end
		end
		error("[user] Path of Building did not come back to the same numbers after trying the change (" .. table.concat(diffs, ", ") .. "). That is a Path of Building quirk with this build, so no result is shown rather than one that could be wrong.", 0)
	end
	dirty = false
	screensOnly = false
end

local function beforeScreen()
	if not screensOnly then
		ensureOriginal()
	end
end


-- PoB scales a socketed rune or soul core line by the item's "increased
-- effect of Socketed Augment Items" for display, and ItemsTab:Save writes
-- that display value back into the item's text and parses it again. When
-- PoB cannot match the line to known runes, the parsed line is scaled once
-- more on the next save, so each save compounds it (Darkness Enthroned:
-- "+95 to Spirit" becomes 181, then 345, …) and the build never settles.
-- The calculation already applies the effect to the line's mods; only the
-- written text compounds. So the text is written as the line stands, and
-- PoB's calculation is untouched.
local function keepRuneLines()
	local Item = common.classes.Item
	if not Item or Item.bdKeepsRuneLines then
		return
	end
	-- BuildRaw sets the display scalars itself before writing, so they are
	-- cleared by standing in for that step while it writes.
	local buildRaw, applyScalars = Item.BuildRaw, Item.ApplySocketedRuneDisplayScalars
	local function clearScalars(self)
		for _, modLine in ipairs(self.runeModLines or { }) do
			modLine.displayValueScalar = nil
		end
	end
	Item.BuildRaw = function(self, ...)
		self.ApplySocketedRuneDisplayScalars = clearScalars
		clearScalars(self)
		local ok, raw = pcall(buildRaw, self, ...)
		self.ApplySocketedRuneDisplayScalars = nil
		if self.runeModLines and self.runeModLines[1] then
			applyScalars(self)
		end
		if not ok then
			error(raw, 0)
		end
		return raw
	end
	Item.bdKeepsRuneLines = true
end

function bd_load(xml)
	keepRuneLines()
	popups = { }
	loadBuildFromXML(xml, "mirrorbound")
	local prompt = takePrompt()
	if prompt then
		error(prompt, 0)
	end
	if #popups > 0 then
		error(table.concat(popups, "\n"), 0)
	end
	local saved, passes, before, after = bd_settle()
	loadedXml = saved
	dirty = false
	collectgarbage("collect")
	return saved, passes, before, after
end

-- Who the loaded build is, as PoB sees it. Read-only.
function bd_identity()
	ensureOriginal()
	local spec = build.spec
	local env = build.calcsTab.mainEnv
	local skill = env and env.player and env.player.mainSkill
	local effect = skill and skill.activeEffect and skill.activeEffect.grantedEffect
	return {
		pobVersion = launch.versionNumber,
		className = spec and spec.curClassName,
		ascendancy = spec and spec.curAscendClassName,
		level = build.characterLevel,
		treeVersion = spec and spec.treeVersion,
		latestTreeVersion = latestTreeVersion,
		mainSkill = effect and effect.name,
	}
end

-- The configuration the loaded build's numbers depend on: every option the
-- build sets that PoB considers relevant to it (PoB's own config-tab
-- visibility rules), plus the enemy type, which always matters. Read-only.
--
-- Each is either a "condition" (a state the player has to keep up in a fight,
-- such as "Is the enemy Shocked?" or a custom modifier) or "scenario" (what
-- fight is being simulated and how PoB calculates it: Enemy Stats, the
-- General section's calculation-mode lists such as the resistance penalty,
-- and campaign rewards).
local configOptions = LoadModule("Modules/ConfigOptions")
local ALWAYS_SHOWN = { enemyIsBoss = true }

local SCENARIO_SECTIONS = { ["Enemy Stats"] = true, ["Quest Rewards"] = true }

local function assumptionKind(section, varData)
	if SCENARIO_SECTIONS[section] or (section == "General" and varData.type == "list") then
		return "scenario"
	end
	return "condition"
end

-- How a saved build switches an option off, the way bd_without_config does
-- by clearing it: nothing (no saved value means PoB's default, which already
-- leaves it off), a value to save ("boolean", "false"), or "none" when no
-- saved value does (PoB's default turns it on and every value applies).
local function offInput(varData)
	local default = varData.defaultState
	if varData.defaultIndex and varData.list then
		default = varData.list[varData.defaultIndex].val
	end
	if default == nil or (varData.type == "check" and default == false)
		or (varData.type == "count" and default == 0) then
		return nil, nil
	elseif varData.type == "check" then
		return "boolean", "false"
	elseif varData.type == "count" then
		return "number", "0"
	end
	return "none", nil
end

local function displayValue(varData, value)
	if varData.type == "list" then
		for _, entry in ipairs(varData.list or { }) do
			if entry.val == value then
				return StripEscapes(tostring(entry.label))
			end
		end
	elseif varData.type == "check" then
		return value and "yes" or "no"
	end
	return tostring(value)
end

function bd_assumptions()
	ensureOriginal()
	local configTab = build.configTab
	local input = configTab.input
	local out, section = { }, ""
	for _, varData in ipairs(configOptions) do
		if varData.section then
			section = varData.section
		elseif varData.var then
			local value = input[varData.var]
			if value == nil and ALWAYS_SHOWN[varData.var] and varData.list then
				local default = varData.list[varData.defaultIndex or 1]
				value = default and default.val
			end
			local control = configTab.varControls[varData.var]
			local relevant = control and control:GetProperty("shown")
			if value ~= nil and value ~= false and value ~= "" and relevant then
				local label = StripEscapes(tostring(varData.label or "")):gsub(":%s*$", "")
				local offAttr, offValue = offInput(varData)
				-- An option PoB cannot switch off (a pick-one list, say) is a
				-- choice of how the fight is calculated, not a condition kept up.
				local kind = offAttr == "none" and "scenario" or assumptionKind(section, varData)

				-- A cleared number falls back to PoB's placeholder for it.
				local fallback = configTab.placeholder[varData.var]
				local numeric = varData.type == "count" or varData.type == "integer"
					or varData.type == "countAllowZero" or varData.type == "float"
				if not numeric or fallback == nil or (fallback == 0 and varData.type == "count") then
					fallback = nil
				end
				out[#out + 1] = {
					fallback = fallback and tostring(fallback),
					offAttr = offAttr,
					offValue = offValue,
					var = varData.var,
					kind = kind,
					section = section,
					label = label ~= "" and label or section,
					value = displayValue(varData, value),
				}
			end
		end
	end
	return out
end

-- Recalculates the loaded build with the given config options unset (as if
-- unticked or cleared in PoB's config tab) and returns PoB's settled output.
-- The options are put back immediately; the recalculation of the original
-- happens lazily (see ensureOriginal).
function bd_without_config(vars)
	assert(loadedXml, "no build loaded")
	local configTab = build.configTab
	local input = configTab.input
	local saved = { }
	for _, var in ipairs(vars) do
		saved[var] = input[var]
		input[var] = nil
	end
	configTab:BuildModList()
	dirty = true
	local ok, xml, passes = pcall(bd_settle)
	for var, value in pairs(saved) do
		input[var] = value
	end
	configTab:BuildModList()
	if not ok then
		error(xml, 0)
	end
	return xml, passes
end

-- Recalculates the original build if a what-if ran since, and checks PoB's
-- output is byte-identical to the original load.
-- The comparison form of PoB's saved output (for tests).
function bd_canonical(xml)
	return canonical(xml)
end

function bd_ensure_original()
	ensureOriginal()
end

function bd_loaded_xml()
	return loadedXml
end

-- PoB's own warnings for the current calculation (unmet attribute
-- requirements, negative Spirit, too many points, …), as its sidebar shows.
local function currentWarnings()
	local out = { }
	for _, line in ipairs(build.controls.warnings and build.controls.warnings.lines or { }) do
		out[#out + 1] = StripEscapes(tostring(line))
	end
	return out
end

-- Numbers from PoB's main output table (the player's calculation, main
-- skill included), including the ones PoB does not save, such as
-- MissingFireResist. Booleans read as 1 or 0; keys PoB did not set are left
-- out.
local function outputValues(keys)
	local output = build.calcsTab.mainOutput or { }
	local out = { }
	for _, key in ipairs(keys) do
		local value = output[key]
		if type(value) == "number" then
			out[key] = value
		elseif type(value) == "boolean" then
			out[key] = value and 1 or 0
		end
	end
	return out
end

-- The least Spirit any skill or support in PoB's data reserves (flat, at
-- any level), or nil if none does.
function bd_cheapest_spirit()
	local least
	for _, skill in pairs(data.skills) do
		for _, level in pairs(skill.levels or { }) do
			local cost = type(level) == "table" and level.spiritReservationFlat
			if cost and cost > 0 and (not least or cost < least) then
				least = cost
			end
		end
	end
	return least
end

function bd_outputs(keys)
	ensureOriginal()
	return outputValues(keys)
end

local function pack(...)
	return { n = select("#", ...), ... }
end

-- Runs `calculate` with extra modifier lines added to PoB's Custom Modifiers
-- box, exactly as if typed there, then puts the box back. Every line must be
-- one PoB reads completely; anything else is an error, never silently
-- ignored. The original is recalculated lazily (see ensureOriginal).
local function withCustomMods(lines, calculate)
	assert(loadedXml, "no build loaded")
	for _, line in ipairs(lines) do
		local mods, extra = modLib.parseMod(line)
		if not mods or extra then
			error('PoB cannot read the modifier "' .. line .. '"', 0)
		end
	end
	local configTab = build.configTab
	local before = configTab.input.customMods
	local added = table.concat(lines, "\n")
	configTab.input.customMods = (before and before ~= "") and (before .. "\n" .. added) or added
	configTab:BuildModList()
	dirty = true
	local results = pack(pcall(calculate))
	configTab.input.customMods = before
	configTab:BuildModList()
	if not results[1] then
		error(results[2], 0)
	end
	return unpack(results, 2, results.n)
end

-- The build with extra modifier lines: PoB's settled output, the requested
-- output values and PoB's warnings.
function bd_with_mods(lines, keys)
	return withCustomMods(lines, function()
		local xml, passes = bd_settle()
		return xml, passes, xml and outputValues(keys), xml and currentWarnings()
	end)
end

-- One recalculation with extra modifier lines, returning only the requested
-- output values: a quick probe for searches, whose answer is then confirmed
-- with bd_with_mods.
function bd_probe_mods(lines, keys)
	return withCustomMods(lines, function()
		build.buildFlag = true
		frame()
		return outputValues(keys)
	end)
end

---------------------------------------------------------------------------
-- Passive tree
---------------------------------------------------------------------------

function bd_warnings()
	ensureOriginal()
	return currentWarnings()
end

-- Normal passive points spent (what the point budget and auto-level use).
local function normalPoints()
	local used, _, _, _, ws1, ws2 = build.spec:CountAllocNodes()
	return used - math.min(ws1 or 0, ws2 or 0)
end

local function ascendancyPoints()
	local _, asc = build.spec:CountAllocNodes()
	return asc
end

-- The numbers a ranking needs, from one calculator output table.
local function summarise(output)
	local minHit
	for _, t in ipairs({ "Physical", "Fire", "Cold", "Lightning", "Chaos" }) do
		local v = output[t .. "MaximumHitTaken"]
		if v and (not minHit or v < minHit) then
			minHit = v
		end
	end
	return {
		fullDps = output.FullDPS or 0,
		combinedDps = output.CombinedDPS or 0,
		minionDps = output.Minion and output.Minion.CombinedDPS or 0,
		ehp = output.TotalEHP or 0,
		minHit = minHit or 0,
		hitDps = output.TotalDPS or 0,
	}
end

local function isTreeCandidate(node)
	return node.type ~= "ClassStart" and node.type ~= "AscendClassStart" and node.type ~= "Socket"
		and not node.ascendancyName and not node.isFreeAllocate and not node.isAttribute
		and node.modKey ~= nil and node.modKey ~= ""
end

-- A node as the Rust side sees it: id, name, type and its stat lines.
local function nodeInfo(node)
	local stats = setmetatable({ }, { __jsontype = "array" })
	for _, line in ipairs(node.sd or { }) do
		stats[#stats + 1] = StripEscapes(tostring(line))
	end
	return { id = node.id, name = node.dn, kind = node.type, stats = stats }
end

-- Weapon set passives (allocMode 1 or 2) have their own point budgets in
-- PoE2, so a swap only ever frees points from the shared main tree.
local function mainTreeOnly(nodes)
	for _, node in ipairs(nodes) do
		if (node.allocMode or 0) ~= 0 then
			return false
		end
	end
	return true
end

local function nodeIds(list)
	local ids = { }
	for _, node in ipairs(list) do
		ids[#ids + 1] = node.id
	end
	return ids
end

-- Screening with PoB's own node calculator (the one behind its power
-- report): every unallocated node within `maxDistance` points, allocated
-- along its path, and every allocated node removed with the nodes that
-- depend on it. Fast and approximate (PoB reuses cached skill results);
-- anything recommended is re-checked exactly with bd_try_tree.
--
-- `part` and `parts` split the work between engines: this call screens the
-- nodes whose position in id order is `part` modulo `parts`.
function bd_tree_screen(maxDistance, part, parts, only)
	ensureOriginal()
	local spec = build.spec
	local calcFunc, baseOutput = build.calcsTab:GetMiscCalculator()
	local granted = build.calcsTab.mainEnv.grantedPassives or { }
	local ids = { }
	for id in pairs(spec.nodes) do ids[#ids + 1] = id end
	table.sort(ids)
	local adds, removes = { }, { }
	for index, id in ipairs(ids) do
		local node = spec.nodes[id]
		if (index - 1) % parts == part and isTreeCandidate(node) and not granted[id] then
			if not node.alloc and node.path and node.pathDist and node.pathDist <= maxDistance
				and (not only or only[id]) then
				local path = { }
				for _, pathNode in ipairs(node.path) do
					path[pathNode] = true
				end
				adds[#adds + 1] = {
					node = nodeInfo(node),
					nodes = nodeIds(node.path), cost = #node.path,
					out = summarise(calcFunc({ addNodes = path }, true)),
				}
			elseif node.alloc and node.depends and #node.depends > 0 and mainTreeOnly(node.depends) then
				local remove, cost = { }, 0
				for _, dep in ipairs(node.depends) do
					remove[dep] = true
					if not dep.ascendancyName and dep.type ~= "ClassStart" then
						cost = cost + 1
					end
				end
				removes[#removes + 1] = {
					node = nodeInfo(node),
					nodes = nodeIds(node.depends), cost = cost,
					out = summarise(calcFunc({ removeNodes = remove }, true)),
				}
			end
		end
	end
	return { base = summarise(baseOutput), adds = adds, removes = removes }
end

-- Screens one combined change with PoB's node calculator.
function bd_tree_screen_change(removeIds, addIds)
	ensureOriginal()
	local spec = build.spec
	local calcFunc = build.calcsTab:GetMiscCalculator()
	local add, remove = { }, { }
	for _, id in ipairs(addIds) do add[spec.nodes[id]] = true end
	for _, id in ipairs(removeIds) do remove[spec.nodes[id]] = true end
	return summarise(calcFunc({ addNodes = add, removeNodes = remove }, true))
end

-- Applies a tree change exactly as clicking in PoB would (DeallocNode for
-- each removal, then AllocNode for each target along PoB's own path), lets
-- PoB recalculate fully, and returns its saved output together with what
-- actually changed. The tree is then restored from PoB's undo state; the
-- byte-identical check in ensureOriginal guards everything after.
function bd_try_tree(removeIds, addIds)
	ensureOriginal()
	local spec = build.spec
	local undo = spec:CreateUndoState()
	local before = { }
	for id in pairs(spec.allocNodes) do before[id] = true end
	local pointsBefore = normalPoints()
	local ascBefore = ascendancyPoints()
	local warningsBefore = { }
	for _, w in ipairs(currentWarnings()) do warningsBefore[w] = true end

	dirty = true
	local ok, result = pcall(function()
		for _, id in ipairs(removeIds) do
			local node = spec.nodes[id]
			if node and node.alloc then spec:DeallocNode(node) end
		end
		for _, id in ipairs(addIds) do
			local node = spec.nodes[id]
			if node and not node.alloc then spec:AllocNode(node) end
		end
		local added, removed = { }, { }
		for id, node in pairs(spec.allocNodes) do
			if not before[id] then added[#added + 1] = nodeInfo(node) end
		end
		for id in pairs(before) do
			if not spec.allocNodes[id] then
				removed[#removed + 1] = nodeInfo(spec.nodes[id])
			end
		end
		local pointsAfter = normalPoints()
		local xml, passes = bd_settle()
		local newWarnings = { }
		for _, w in ipairs(currentWarnings()) do
			if not warningsBefore[w] then newWarnings[#newWarnings + 1] = w end
		end
		return { xml = xml, passes = passes, added = added, removed = removed,
			pointsBefore = pointsBefore, pointsAfter = pointsAfter,
			ascBefore = ascBefore, ascAfter = ascendancyPoints(), newWarnings = newWarnings }
	end)
	spec:RestoreUndoState(undo)
	build.buildFlag = true
	if not ok then
		error(result, 0)
	end
	return result
end

-- Mod lines on equipped items and socketed jewels that PoB cannot parse
-- (red in PoB's item tooltips). No number PoB produces includes them.
function bd_unsupported()
	ensureOriginal()
	local out = { }
	local itemsTab = build.itemsTab
	local function scan(slotName, item)
		for _, list in ipairs({ item.enchantModLines, item.runeModLines, item.implicitModLines, item.explicitModLines, item.buffModLines }) do
			for _, modLine in ipairs(list or { }) do
				local active = not item.CheckModLineVariant or item:CheckModLineVariant(modLine)
				if modLine.extra and active then
					out[#out + 1] = { slot = slotName, item = tostring(item.name), line = StripEscapes(tostring(modLine.line)) }
				end
			end
		end
	end
	-- orderedSlots includes tree jewel sockets; only allocated ones count.
	for _, slot in ipairs(itemsTab.orderedSlots) do
		local item = slot.selItemId and itemsTab.items[slot.selItemId]
		local allocated = not slot.nodeId or build.spec.allocNodes[slot.nodeId]
		if item and not slot.inactive and allocated then
			scan(slot.slotName, item)
		end
	end
	table.sort(out, function(a, b) return a.slot < b.slot or (a.slot == b.slot and a.line < b.line) end)
	return out
end

---------------------------------------------------------------------------
-- Items
---------------------------------------------------------------------------

-- Errors meant for the user start with "[user] "; the engine shows them as
-- written instead of as a PoB failure.

-- An item from its text (as the game copies it with Ctrl+C, or as PoB
-- writes it), exactly as given: quality and rolls are not changed.
local function readItem(raw)
	local ok, item = pcall(new, "Item", raw)
	if not ok or not item.base then
		error("[user] PoB cannot read this item. Copy it in game with Ctrl+C and paste all of its text.", 0)
	end
	return item
end

-- The slots an item can go in, with a display label: the active item
-- set's shown equipment slots (not weapon swap) and the allocated passive
-- tree jewel sockets, numbered in tree order ("Jewel socket 2").
local function equipSlots(item)
	local itemsTab = build.itemsTab
	local out, sockets = { }, { }
	for _, slot in ipairs(itemsTab.orderedSlots) do
		if slot.nodeId then
			if build.spec.allocNodes[slot.nodeId] then
				sockets[#sockets + 1] = slot
			end
		elseif not slot.slotName:find("Swap") and slot:IsShown() and itemsTab:IsItemValidForSlot(item, slot.slotName) then
			out[#out + 1] = { slot = slot, label = slot.slotName }
		end
	end
	table.sort(sockets, function(a, b) return a.nodeId < b.nodeId end)
	for i, slot in ipairs(sockets) do
		if itemsTab:IsItemValidForSlot(item, slot.slotName) then
			out[#out + 1] = { slot = slot, label = "Jewel socket " .. i }
		end
	end
	return out
end

-- What PoB makes of an item: its name, the slots it fits (with what the
-- build has there now) and the lines PoB cannot read.
function bd_item_info(raw)
	ensureOriginal()
	local item = readItem(raw)
	local slots, unread = { }, { }
	for _, fit in ipairs(equipSlots(item)) do
		local current = build.itemsTab.items[fit.slot.selItemId]
		slots[#slots + 1] = { slot = fit.slot.slotName, label = fit.label, current = current and current.name or nil }
	end
	for _, list in ipairs({ item.enchantModLines, item.runeModLines, item.implicitModLines, item.explicitModLines }) do
		for _, modLine in ipairs(list or { }) do
			if modLine.extra then
				unread[#unread + 1] = modLine.line
			end
		end
	end
	return { name = item.name, rarity = item.rarity, slots = slots, unread = unread }
end

-- The build with the item equipped in `slotName` instead of what is there:
-- PoB's settled output and its warnings. The item is removed again
-- afterwards; the original is recalculated lazily (see ensureOriginal).
function bd_with_item(raw, slotName)
	assert(loadedXml, "no build loaded")
	local itemsTab = build.itemsTab
	local item = readItem(raw)
	local slot
	for _, fit in ipairs(equipSlots(item)) do
		if fit.slot.slotName == slotName then
			slot = fit.slot
		end
	end
	if not slot then
		error("[user] This item cannot go in " .. tostring(slotName), 0)
	end
	local previous = slot.selItemId
	-- An item that grants a skill has its own skill group: PoB drops the
	-- worn item's group and appends one for the new item, so the list is
	-- put back as it was afterwards.
	local skillsTab = build.skillsTab
	local groups = { }
	for i, group in ipairs(skillsTab.socketGroupList) do groups[i] = group end
	local mainGroup = build.mainSocketGroup
	itemsTab:AddItem(item, true)
	slot:SetSelItemId(item.id)
	dirty = true
	local ok, xml, passes = pcall(bd_settle)
	local warnings = ok and currentWarnings()
	slot:SetSelItemId(previous)
	for i = #skillsTab.socketGroupList, 1, -1 do skillsTab.socketGroupList[i] = nil end
	for i, group in ipairs(groups) do skillsTab.socketGroupList[i] = group end
	build.mainSocketGroup = mainGroup
	for i, id in ipairs(itemsTab.itemOrderList) do
		if id == item.id then
			table.remove(itemsTab.itemOrderList, i)
			break
		end
	end
	itemsTab.items[item.id] = nil
	itemsTab:PopulateSlots()
	if not ok then
		error(xml, 0)
	end
	return xml, passes, warnings
end

---------------------------------------------------------------------------
-- Gear: what each stat is worth in a slot
---------------------------------------------------------------------------

local tradeHelpers = LoadModule("Classes/TradeHelpers")
-- PoB's table of trade-site stats with their roll ranges per item
-- category (Data/QueryMods.lua, generated from game data), loaded once.
local queryMods

local function gearSlot(slotName)
	local itemsTab = build.itemsTab
	local slot = itemsTab.slots[slotName]
	local item = slot and not slot.nodeId and itemsTab.items[slot.selItemId]
	if not item then
		return nil
	end
	local tradeCategory, category = tradeHelpers.getTradeCategory(slotName, item)
	if not category or slotName:find("Flask") or slotName:find("Charm") then
		return nil
	end
	return slot, item, tradeCategory, category
end

-- Equipment slots worn with an item that a trade search can replace: the
-- active item set's shown slots, not weapon swap, flasks or charms.
function bd_gear_slots()
	ensureOriginal()
	local out = { }
	for _, slot in ipairs(build.itemsTab.orderedSlots) do
		if not slot.slotName:find("Swap") and slot:IsShown() then
			local _, item, tradeCategory, category = gearSlot(slot.slotName)
			if item then
				out[#out + 1] = {
					slot = slot.slotName,
					item = item.name,
					base = item.baseName,
					rarity = item.rarity,
					category = category,
					tradeCategory = tradeCategory,
				}
			end
		end
	end
	return out
end

-- Trade stats that can roll on an item category, in a fixed order so
-- workers can split them.
local function statCandidates(category)
	queryMods = queryMods or LoadModule("Data/QueryMods.lua")
	local list = { }
	for _, group in ipairs({ "Explicit", "Implicit" }) do
		for _, entry in pairs(queryMods[group] or { }) do
			if entry[category] then
				list[#list + 1] = entry
			end
		end
	end
	table.sort(list, function(a, b) return a.tradeMod.id < b.tradeMod.id end)
	return list
end

-- The mod line for a trade stat at the middle of its roll range for the
-- category, written the way PoB's own trade search tests it; nil for stats
-- that only roll negative values.
local function midRollLine(entry, category)
	local range = entry[category]
	local value = math.ceil((range.max - range.min) * 0.5 + range.min)
	if value < 0 then
		return nil
	end
	local special = entry.specialCaseData or { }
	local line
	if value == 1 and special.overrideModLineSingular then
		line = special.overrideModLineSingular
	elseif value ~= 1 and special.overrideModLinePlural then
		line = special.overrideModLinePlural
	else
		line = special.overrideModLine or entry.tradeMod.text
	end
	if line:find("+#") then
		line = line:gsub("#", value)
	elseif entry.usePositiveSign then
		line = line:gsub("#", "+" .. value)
	else
		line = line:gsub("+?#", value)
	end
	return (line:gsub("%(Local%)", "")), value
end

-- What each trade stat that can roll in `slotName` is worth: a blank rare
-- of the worn item's base replaces the worn item, then gets the stat alone
-- at a mid roll, measured with PoB's calculator (the one behind its own
-- trade search; it does not change the build). Only every `parts`-th
-- candidate starting at `part` is measured, so workers can split them.
function bd_stat_values(slotName, part, parts)
	ensureOriginal()
	local slot, item, _, category = gearSlot(slotName)
	if not slot then
		error("[user] Nothing a trade search can replace is worn in " .. tostring(slotName), 0)
	end
	local blank = new("Item", "Rarity: RARE\nStat Tester\n" .. item.baseName)
	local calcFunc, baseOutput = build.calcsTab:GetMiscCalculator()
	local blankOutput = calcFunc({ repSlotName = slotName, repItem = blank }, true)
	local stats = { }
	for index, entry in ipairs(statCandidates(category)) do
		if (index - 1) % parts == part then
			local line, value = midRollLine(entry, category)
			if line then
				blank.explicitModLines = { { line = line, custom = true } }
				blank:BuildAndParseRaw()
				local unread = (blank.modList and #blank.modList == 0)
					or (blank.slotModList and #blank.slotModList[1] == 0 and #blank.slotModList[2] == 0)
				if not unread then
					stats[#stats + 1] = {
						id = entry.tradeMod.id,
						line = line,
						value = value,
						out = summarise(calcFunc({ repSlotName = slotName, repItem = blank }, true)),
					}
				end
			end
		end
	end
	return { current = summarise(baseOutput), blank = summarise(blankOutput), stats = stats }
end

---------------------------------------------------------------------------
-- Skills and roll data for the diagnosis
---------------------------------------------------------------------------

-- Every active skill in the build's enabled skill groups, by name: whether
-- it is in the main skill group, counted in Full DPS, or socketed by the
-- player (not only granted by an item or the tree).
function bd_skill_usage()
	ensureOriginal()
	local out = { }
	for index, group in ipairs(build.skillsTab.socketGroupList) do
		if group.enabled ~= false then
			for _, gem in ipairs(group.gemList or { }) do
				local effect = gem.grantedEffect or (gem.gemData and gem.gemData.grantedEffect)
				if effect and effect.name and not effect.support then
					local entry = out[effect.name] or { main = false, fullDps = false, socketed = false }
					entry.main = entry.main or index == build.mainSocketGroup
					entry.fullDps = entry.fullDps or group.includeInFullDPS == true
					-- An imported character lists item-granted skills (a unique
					-- wand's spell, say) as ordinary skill groups; PoB's skill data
					-- still marks them.
					local granted = group.source or gem.fromItem or gem.fromTree or effect.fromItem or effect.fromTree
					entry.socketed = entry.socketed or not granted
					out[effect.name] = entry
				end
			end
		end
	end
	return out
end

-- Where a stat (its trade text, such as "#% to Chaos Resistance") rolls as
-- an explicit mod, from PoB's roll data: one row per item category with the
-- lowest and highest roll there. Jewel radius/base duplicates are left out
-- (AnyJewel covers jewels).
function bd_roll_ranges(text)
	queryMods = queryMods or LoadModule("Data/QueryMods.lua")
	local byCategory = { }
	for _, entry in pairs(queryMods.Explicit or { }) do
		if entry.tradeMod and entry.tradeMod.text == text then
			for category, range in pairs(entry) do
				if type(range) == "table" and range.min and range.max
					and category ~= "RadiusJewel" and category ~= "BaseJewel" then
					local row = byCategory[category]
					if row then
						row.min = math.min(row.min, range.min)
						row.max = math.max(row.max, range.max)
					else
						byCategory[category] = { category = category, min = range.min, max = range.max }
					end
				end
			end
		end
	end
	local out = { }
	for _, row in pairs(byCategory) do
		out[#out + 1] = row
	end
	table.sort(out, function(a, b) return a.category < b.category end)
	return out
end

-- "+1 to Level of all … Skills" lines for every such mod in PoB's trade
-- data, sorted.
function bd_level_lines()
	queryMods = queryMods or LoadModule("Data/QueryMods.lua")
	local seen, out = { }, { }
	for _, group in pairs(queryMods) do
		for _, entry in pairs(group) do
			local text = type(entry) == "table" and entry.tradeMod and entry.tradeMod.text
			if text and text:find("^# to Level of all ") and (text:find("Skills$") or text:find("Skill Gems$")) then
				local line = text:gsub("^#", "+1")
				if not seen[line] then
					seen[line] = true
					out[#out + 1] = line
				end
			end
		end
	end
	table.sort(out)
	return out
end

---------------------------------------------------------------------------
-- Lookups for the assistant: the loaded build and PoB's game data as JSON
---------------------------------------------------------------------------

local json = require("dkjson")

-- An empty Lua table encodes as an empty JSON array.
local function list(t)
	return setmetatable(t, { __jsontype = "array" })
end

local function itemLines(item)
	local out = list({ })
	local groups = {
		{ "enchant", item.enchantModLines }, { "rune", item.runeModLines },
		{ "implicit", item.implicitModLines }, { "explicit", item.explicitModLines },
	}
	for _, group in ipairs(groups) do
		for _, modLine in ipairs(group[2] or { }) do
			if item:CheckModLineVariant(modLine) then
				out[#out + 1] = {
					kind = group[1],
					line = StripEscapes(modLine.line),
					crafted = modLine.crafted or nil,
					fractured = modLine.fractured or nil,
					unread = modLine.extra and true or nil,
				}
			end
		end
	end
	return out
end

-- What the build wears, socketed and allocated, as PoB holds it: items by
-- slot with their mod lines, skill groups with their gems, and the
-- keystones, notables and ascendancy passives with PoB's text for each.
function bd_build_details()
	ensureOriginal()
	local itemsTab = build.itemsTab
	local items = list({ })
	for _, slot in ipairs(itemsTab.orderedSlots) do
		local item = slot.selItemId and itemsTab.items[slot.selItemId]
		local shown = slot.nodeId and build.spec.allocNodes[slot.nodeId] or (not slot.nodeId and slot:IsShown())
		if item and shown and not slot.slotName:find("Swap") then
			items[#items + 1] = {
				slot = slot.slotName,
				name = item.name,
				base = item.baseName,
				rarity = item.rarity,
				quality = item.quality,
				corrupted = item.corrupted or nil,
				lines = itemLines(item),
			}
		end
	end
	local skills = list({ })
	for index, group in ipairs(build.skillsTab.socketGroupList) do
		local gems = list({ })
		for _, gem in ipairs(group.gemList or { }) do
			local effect = gem.grantedEffect or (gem.gemData and gem.gemData.grantedEffect)
			gems[#gems + 1] = {
				name = effect and effect.name or gem.nameSpec,
				level = gem.level,
				quality = gem.quality,
				enabled = gem.enabled ~= false,
				support = effect and effect.support or false,
			}
		end
		skills[#skills + 1] = {
			label = group.label ~= "" and group.label or nil,
			slot = group.slot,
			enabled = group.enabled ~= false,
			main = index == build.mainSocketGroup,
			inFullDps = group.includeInFullDPS == true,
			grantedBy = group.source,
			gems = gems,
		}
	end
	local passives = { keystones = list({ }), notables = list({ }), ascendancy = list({ }) }
	for _, node in pairs(build.spec.allocNodes) do
		local kind = node.ascendancyName and (node.isNotable and "ascendancy")
			or node.type == "Keystone" and "keystones"
			or node.type == "Notable" and "notables"
		if kind and node.dn then
			passives[kind][#passives[kind] + 1] = { name = node.dn, stats = list(node.sd and { unpack(node.sd) } or { }) }
		end
	end
	for _, group in pairs(passives) do
		table.sort(group, function(a, b) return a.name < b.name end)
	end
	return json.encode({ items = items, skills = skills, passives = passives })
end

-- Numbers in PoB's output for the loaded build whose key contains `filter`
-- (any case), sorted by key, at most `limit`.
function bd_output_keys(filter, limit)
	ensureOriginal()
	local needle = filter:lower()
	local keys = { }
	for key, value in pairs(build.calcsTab.mainOutput or { }) do
		if type(key) == "string" and type(value) == "number" and key:lower():find(needle, 1, true) then
			keys[#keys + 1] = key
		end
	end
	table.sort(keys)
	local out = list({ })
	for i = 1, math.min(#keys, limit) do
		out[i] = { key = keys[i], value = build.calcsTab.mainOutput[keys[i]] }
	end
	return json.encode({ total = #keys, stats = out })
end

local function uniqueName(raw)
	return raw:match("^%s*([^\r\n]+)")
end

-- Unique items in PoB's data whose name matches `query`: the item's text as
-- PoB stores it (roll ranges, variants), for an exact name; otherwise the
-- names that contain it, with the text of the first few.
function bd_find_unique(query)
	local needle = query:lower():gsub("^%s+", ""):gsub("%s+$", "")
	local exact, partial = nil, { }
	for _, typeList in pairs(data.uniques) do
		for _, raw in pairs(typeList) do
			local name = type(raw) == "string" and uniqueName(raw)
			if name then
				local lower = name:lower()
				if lower == needle then
					exact = raw
				elseif lower:find(needle, 1, true) then
					partial[#partial + 1] = raw
				end
			end
		end
	end
	local found = list({ })
	if exact then
		found[1] = { name = uniqueName(exact), text = exact:gsub("^%s+", ""):gsub("%s+$", "") }
	else
		table.sort(partial, function(a, b) return uniqueName(a) < uniqueName(b) end)
		for i, raw in ipairs(partial) do
			found[i] = { name = uniqueName(raw), text = i <= 3 and raw:gsub("^%s+", ""):gsub("%s+$", "") or nil }
			if i == 12 then break end
		end
	end
	return json.encode({ query = query, exact = exact ~= nil, items = found })
end

-- Fields of a skill level worth showing (cost, cooldown, reservation, …).
local function levelFields(level)
	local out = { }
	for key, value in pairs(level or { }) do
		if type(key) == "string" and (type(value) == "number" or type(value) == "table") and key ~= "statInterpolation" then
			out[key] = value
		end
	end
	return out
end

-- A gem from PoB's data by name (any case): its description, tags,
-- requirements, and what it does at `level` in the game's own wording, from
-- PoB's stat descriptions. Close names are listed when none matches exactly.
function bd_gem_info(query, level)
	local needle = query:lower():gsub("^%s+", ""):gsub("%s+$", "")
	local gem, close = nil, list({ })
	for _, entry in pairs(data.gems) do
		local name = entry.name and entry.name:lower()
		if name == needle then
			gem = entry
		elseif name and name:find(needle, 1, true) and #close < 12 then
			close[#close + 1] = entry.name
		end
	end
	if not gem then
		table.sort(close)
		return json.encode({ query = query, found = false, close = close })
	end
	local effect = data.skills[gem.grantedEffectId]
	if not effect then
		return json.encode({ query = query, found = false, close = close })
	end
	level = math.max(1, math.min(level or gem.naturalMaxLevel or 20, 40))
	local sets = list({ })
	for _, statSet in ipairs(effect.statSets or { }) do
		local stats = calcLib.buildSkillInstanceStats({ level = level, quality = 0 }, effect, statSet, false)
		local lines = data.describeStats(stats, statSet.statDescriptionScope)
		sets[#sets + 1] = { label = statSet.label, lines = list(lines or { }) }
	end
	local quality = list({ })
	for _, stat in ipairs(effect.qualityStats or { }) do
		local statSet = effect.statSets and effect.statSets[((stat[3] or { })[1] or 0) + 1] or (effect.statSets or { })[1]
		if statSet then
			for _, line in ipairs(data.describeStats({ [stat[1]] = 20 * stat[2] }, statSet.statDescriptionScope, true) or { }) do
				quality[#quality + 1] = line
			end
		end
	end
	return json.encode({
		query = query,
		found = true,
		name = gem.name,
		support = effect.support or false,
		gemType = gem.gemType,
		tags = gem.tagString,
		requirements = { str = gem.reqStr, dex = gem.reqDex, int = gem.reqInt },
		maxLevel = gem.naturalMaxLevel,
		description = effect.description,
		castTime = effect.castTime,
		level = level,
		levelData = levelFields(effect.levels and effect.levels[level]),
		statSets = sets,
		qualityAt20 = quality,
	})
end

---------------------------------------------------------------------------
-- Gems: what is socketed, and what-ifs that change it
---------------------------------------------------------------------------

local function gemEffect(gem)
	return gem.grantedEffect or (gem.gemData and gem.gemData.grantedEffect)
end

-- Every skill group as PoB holds it: its gems (with PoB's data on each), the
-- active skills it makes, and the support gems PoB says can support one of
-- them. Item-granted groups are listed but marked, since their skill cannot
-- be swapped.
-- The character level each gem level needs, from PoB's gem data.
local function levelReqs(levels)
	local out = list({ })
	for i, level in ipairs(levels) do out[i] = level.levelRequirement or 0 end
	return out
end

-- The highest level of a skill gem the character can use now: its level
-- requirement met, and its attribute requirements met by the character's
-- current attributes.
local function metLevel(gemData, levels)
	local output = build.calcsTab.mainOutput or { }
	local charLevel = build.characterLevel or 1
	local best
	for level = 1, gemData.naturalMaxLevel or #levels do
		local data = levels[level]
		if not data or (data.levelRequirement or 0) > charLevel then break end
		local ok = true
		for _, attr in ipairs({ "Str", "Dex", "Int" }) do
			local need = calcLib.getGemStatRequirement(data.levelRequirement or 0, gemData["req" .. attr] or 0, false)
			if need > (output[attr] or 0) then ok = false end
		end
		if ok then best = level end
	end
	return best
end

function bd_gem_groups()
	ensureOriginal()
	local groups = list({ })
	for index, group in ipairs(build.skillsTab.socketGroupList) do
		local gems = list({ })
		for gemIndex, gem in ipairs(group.gemList or { }) do
			local effect = gemEffect(gem)
			local gemData = gem.gemData
			gems[#gems + 1] = {
				index = gemIndex,
				name = gem.nameSpec ~= "" and gem.nameSpec or (effect and effect.name) or "",
				id = gem.gemId,
				support = effect and effect.support or false,
				level = gem.level,
				quality = gem.quality or 0,
				enabled = gem.enabled ~= false,
				maxLevel = gemData and gemData.naturalMaxLevel,
				levels = effect and effect.levels and #effect.levels,
				tier = gemData and gemData.Tier,
				family = gemData and gemData.gemFamily,
				gemType = gemData and gemData.gemType,
				reqLevel = gem.reqLevel,
				levelReqs = effect and effect.levels and levelReqs(effect.levels),
				persistent = (gemData and gemData.tags and gemData.tags.persistent) and true or false,
				metLevel = effect and effect.levels and gemData and not (effect.support) and metLevel(gemData, effect.levels) or nil,
				fromItem = (gem.fromItem or (effect and effect.fromItem)) and true or false,
			}
		end
		local skills = list({ })
		local supportable = list({ })
		local seen = { }
		for _, activeSkill in ipairs(group.displaySkillList or { }) do
			skills[#skills + 1] = activeSkill.activeEffect.grantedEffect.name
			for gemId, gemData in pairs(data.gems) do
				local effect = gemData.grantedEffect
				if not seen[gemId] and effect and effect.support and not effect.hidden
					and gemData.gemType == "Support"
					and calcLib.canGrantedEffectSupportActiveSkill(effect, activeSkill) then
					seen[gemId] = true
					supportable[#supportable + 1] = gemId
				end
			end
		end
		table.sort(supportable)
		groups[#groups + 1] = {
			index = index,
			label = group.label or "",
			slot = group.slot or "",
			enabled = group.enabled ~= false,
			fullDps = group.includeInFullDPS == true,
			main = index == build.mainSocketGroup,
			source = group.source and true or false,
			gems = gems,
			skills = skills,
			supportable = supportable,
		}
	end
	return json.encode(groups)
end

-- A support gem's PoB data, by id: what the Rust side needs to name and
-- price it.
function bd_support_info(ids)
	local out = { }
	for _, id in ipairs(ids) do
		local gemData = data.gems[id]
		if gemData then
			out[id] = {
				name = gemData.name,
				tier = gemData.Tier,
				family = gemData.gemFamily,
				reqStr = gemData.reqStr, reqDex = gemData.reqDex, reqInt = gemData.reqInt,
				reqLevel = gemData.grantedEffect and gemData.grantedEffect.levels
					and gemData.grantedEffect.levels[1] and gemData.grantedEffect.levels[1].levelRequirement or 0,
			}
		end
	end
	return json.encode(out)
end

-- Applies gem changes to the loaded build. Each change is a table:
--   { op = "gem", group = g, gem = i, id = "<gem id>" }  replace a gem
--   { op = "add", group = g, id = "<gem id>" }           add a gem to a group
--   { op = "level", group = g, gem = i, value = n }
--   { op = "quality", group = g, gem = i, value = n }
--   { op = "gemOff", group = g, gem = i }                 untick a gem
--   { op = "groupOff", group = g }                        untick a group
-- Returns a function that puts every touched group back exactly.
local function applyGemChanges(changes)
	local groups = build.skillsTab.socketGroupList
	local saved = { }
	local function keep(g)
		local group = groups[g]
		if not group then
			error("[user] There is no skill group " .. tostring(g), 0)
		end
		if not saved[g] then
			-- Every field of every gem: calculating can write onto gems
			-- other than the changed one (a minion support sets the minion
			-- choice on the whole group).
			local gems = { }
			for i, gem in ipairs(group.gemList) do
				local fields = { }
				for k, v in pairs(gem) do fields[k] = v end
				gems[i] = { gem = gem, fields = fields }
			end
			saved[g] = { enabled = group.enabled, count = #group.gemList, gems = gems }
		end
		return group
	end
	local function gemAt(group, g, i)
		local gem = group.gemList[i]
		if not gem then
			error("[user] Skill group " .. g .. " has no gem " .. tostring(i), 0)
		end
		return gem
	end
	local function restore()
		for g, state in pairs(saved) do
			local group = groups[g]
			group.enabled = state.enabled
			for i = #group.gemList, state.count + 1, -1 do
				table.remove(group.gemList, i)
			end
			for i, old in ipairs(state.gems) do
				local gem = old.gem
				group.gemList[i] = gem
				for k in pairs(gem) do gem[k] = nil end
				for k, v in pairs(old.fields) do gem[k] = v end
			end
			build.skillsTab:ProcessSocketGroup(group)
		end
		build.buildFlag = true
	end
	local ok, err = pcall(function()
		for _, change in ipairs(changes) do
			local g = change.group
			local group = keep(g)
			if change.op == "gem" or change.op == "add" then
				local gemData = data.gems[change.id]
				if not gemData then
					error("[user] Path of Building has no gem " .. tostring(change.id), 0)
				end
				local gem
				if change.op == "add" then
					gem = { level = 1, quality = 0, enabled = true, enableGlobal1 = true, enableGlobal2 = true,
						count = 1, corruptLevel = 0, corrupted = false, statSet = { index = 1 }, statSetCalcs = { index = 1 } }
					table.insert(group.gemList, gem)
				else
					gem = gemAt(group, g, change.gem)
				end
				gem.gemId = gemData.id
				gem.skillId = gemData.grantedEffectId
				gem.nameSpec = gemData.name
				gem.level = gemData.naturalMaxLevel or gem.level
				gem.quality = gem.quality or 0
				gem.enabled = true
			elseif change.op == "level" then
				gemAt(group, g, change.gem).level = change.value
			elseif change.op == "quality" then
				gemAt(group, g, change.gem).quality = change.value
			elseif change.op == "gemOff" then
				gemAt(group, g, change.gem).enabled = false
			elseif change.op == "groupOff" then
				group.enabled = false
			else
				error("unknown gem change " .. tostring(change.op), 0)
			end
			build.skillsTab:ProcessSocketGroup(group)
		end
	end)
	dirty = true
	if not ok then
		restore()
		error(err, 0)
	end
	return restore
end

-- The build with gem changes: PoB's settled output, the requested output
-- values and PoB's warnings. The build is restored afterwards.
function bd_with_gems(changes, keys)
	assert(loadedXml, "no build loaded")
	ensureOriginal()
	local restore = applyGemChanges(changes)
	local ok, xml, passes = pcall(bd_settle)
	local values = ok and xml and outputValues(keys)
	local warnings = ok and xml and currentWarnings()
	restore()
	if not ok then
		error(xml, 0)
	end
	return xml, passes, values, warnings
end

-- One recalculation with gem changes, returning only the requested output
-- values: a quick screen whose answer is then confirmed with bd_with_gems.
function bd_probe_gems(changes, keys)
	assert(loadedXml, "no build loaded")
	ensureOriginal()
	local restore = applyGemChanges(changes)
	local ok, values = pcall(function()
		build.buildFlag = true
		frame()
		return outputValues(keys)
	end)
	restore()
	if not ok then
		error(values, 0)
	end
	return values
end

-- In a screen, the id that means "this gem switched off".
local OFF = "off"

-- Screens many gems for one place in a skill group with PoB's fast
-- calculator (the one PoB's gem picker sorts by): each id is tried in turn
-- as gem `gemIndex` of group `g` (or as a new gem when gemIndex is past the
-- end), and the requested outputs are returned per id; the id "off" tries
-- the group without the gem there. Minion values are
-- read from "Minion.<key>". A screen only ranks; what it finds is confirmed
-- with bd_with_gems.
function bd_screen_gems(g, gemIndex, ids, keys)
	assert(loadedXml, "no build loaded")
	beforeScreen()
	local group = build.skillsTab.socketGroupList[g]
	if not group then
		error("[user] There is no skill group " .. tostring(g), 0)
	end
	local calcFunc = build.calcsTab:GetMiscCalculator()
	-- EHP is the slow part of a calculation: skipped when no defence
	-- number is asked for.
	local wantsDefence = false
	for _, key in ipairs(keys) do
		if key:find("EHP") or key:find("MaximumHit") then wantsDefence = true end
	end
	local fast = { nodeAlloc = true, requirementsItems = true, requirementsGems = true, skipEHP = not wantsDefence }
	local gemList = group.gemList
	-- Calculating with a gem can leave fields on the instance (a minion
	-- choice, say), so every field is put back as it was.
	local old = gemList[gemIndex]
	local saved = { }
	for k, v in pairs(old or { }) do saved[k] = v end
	-- The other gems too: a minion support sets the minion choice on the
	-- whole group.
	local others = { }
	for i, gem in ipairs(gemList) do
		if i ~= gemIndex then
			local fields = { }
			for k, v in pairs(gem) do fields[k] = v end
			others[gem] = fields
		end
	end
	local out = { }
	dirty = true
	screensOnly = true
	local ok, err = pcall(function()
		for _, id in ipairs(ids) do
			local gemData = data.gems[id]
			if id == OFF and old then
				-- The group without this gem.
				old.enabled = false
				local values = { }
				local output = calcFunc(nil, nil, fast)
				for _, key in ipairs(keys) do
					local minionKey = key:match("^Minion%.(.+)$")
					local value = minionKey and output.Minion and output.Minion[minionKey] or (not minionKey and output[key])
					if type(value) == "number" then values[key] = value end
				end
				out[id] = values
				old.enabled = saved.enabled
			elseif gemData then
				local gem = gemList[gemIndex]
				if not gem then
					gem = { quality = 0, count = 1, enabled = true, enableGlobal1 = true, enableGlobal2 = true,
						corruptLevel = 0, corrupted = false, statSet = { index = 1 }, statSetCalcs = { index = 1 } }
					gemList[gemIndex] = gem
				end
				gem.gemData = gemData
				gem.gemId, gem.skillId, gem.nameSpec = gemData.id, gemData.grantedEffectId, gemData.name
				gem.level = gemData.naturalMaxLevel or 1
				local output = calcFunc(nil, nil, fast)
				local values = { }
				for _, key in ipairs(keys) do
					local minionKey = key:match("^Minion%.(.+)$")
					local value
					if minionKey then
						value = output.Minion and output.Minion[minionKey]
					else
						value = output[key]
					end
					if type(value) == "number" then
						values[key] = value
					end
				end
				out[id] = values
			end
		end
	end)
	if old then
		for k in pairs(old) do old[k] = nil end
		for k, v in pairs(saved) do old[k] = v end
	else
		gemList[gemIndex] = nil
	end
	for gem, fields in pairs(others) do
		for k in pairs(gem) do gem[k] = nil end
		for k, v in pairs(fields) do gem[k] = v end
	end
	build.skillsTab:ProcessSocketGroup(group)
	build.buildFlag = true
	if not ok then
		error(err, 0)
	end
	return out
end

---------------------------------------------------------------------------
-- Gear: real mod swaps on worn items
---------------------------------------------------------------------------

-- A mod line with its numbers taken out, for matching worn lines to PoB's
-- mod table: "+(6-10)% to Fire Resistance" and "+8% to Fire Resistance"
-- both become "#% to fire resistance".
local function lineKey(line)
	line = line:gsub("{[^}]*}", "")
	line = line:gsub("[%+%-]?%(%-?[%d%.]+%-%-?[%d%.]+%)", "#")
	line = line:gsub("[%+%-]?%d+%.?%d*", "#")
	return line:lower():gsub("^%s+", ""):gsub("%s+$", "")
end

-- The number in a worn line, for telling tiers apart.
local function lineValue(line)
	return tonumber((line:gsub("{[^}]*}", "")):match("(%-?[%d%.]+)"))
end

-- Lowest and highest value a mod line can roll: "+(6-10)%" -> 6, 10.
local function lineRange(line)
	local lo, hi = line:match("%((%-?[%d%.]+)%-(%-?[%d%.]+)%)")
	if lo then return tonumber(lo), tonumber(hi) end
	local v = lineValue(line)
	return v, v
end

-- The worn item's explicit mods matched to PoB's mod table (prefix or
-- suffix, group, tier), and every mod group its base can roll at its item
-- level that it does not have yet, each at its best tier there.
-- Trade-site stat ids by mod line key for an item category, preferring
-- the local stat where both exist.
local function tradeIds(category)
	queryMods = queryMods or LoadModule("Data/QueryMods.lua")
	local ids = { }
	for _, entry in pairs(queryMods.Explicit or { }) do
		if entry[category] then
			local text = entry.tradeMod.text
			local isLocal = text:find("%(Local%)") ~= nil
			local key = lineKey((text:gsub("%s*%(Local%)", "")))
			if not ids[key] or isLocal then
				ids[key] = entry.tradeMod.id
			end
		end
	end
	return ids
end

-- Character level an item needs for a mod tier (PoB's Item:Craft rule).
local function modNeed(mod)
	return math.floor((mod.level or 0) * 0.8)
end

-- With `charLevel`, each group's tier is the best a character of that level
-- can wear (from any item level), groups the item already has are included
-- (for a better tier), and the group's top tier is added as `later` when a
-- character of that level cannot wear it yet.
local function gearMods(item, category, charLevel)
	local affixes = item.affixes or data.itemMods.Item
	local ilvl = item.itemLevel or 100
	local byKey = { }
	for modId, mod in pairs(affixes) do
		if (mod.type == "Prefix" or mod.type == "Suffix") and item:GetModSpawnWeight(mod) > 0 then
			local key = lineKey(mod[1] or "")
			byKey[key] = byKey[key] or { }
			table.insert(byKey[key], { id = modId, mod = mod })
		end
	end
	local mods = list({ })
	local have = { }
	local used = { }
	for i, modLine in ipairs(item.explicitModLines) do
		if not used[i] and not modLine.crafted and not modLine.fractured then
			local key = lineKey(modLine.line)
			local value = lineValue(modLine.line)
			local match
			for _, entry in ipairs(byKey[key] or { }) do
				local lo, hi = lineRange(entry.mod[1])
				if value and lo and value >= math.min(lo, hi) and value <= math.max(lo, hi) then
					if not match or entry.mod.level > match.mod.level then
						match = entry
					end
				end
			end
			if not match then
				-- A value past every tier PoB lists (a quality or essence
				-- roll, say): the same mod at its top tier.
				for _, entry in ipairs(byKey[key] or { }) do
					if not match or entry.mod.level > match.mod.level then
						match = entry
					end
				end
			end
			local lines = list({ i })
			if match and #match.mod > 1 then
				-- A hybrid mod: its other lines are the next worn lines.
				for j = 2, #match.mod do
					local next = item.explicitModLines[i + j - 1]
					if next and lineKey(next.line) == lineKey(match.mod[j]) then
						lines[#lines + 1] = i + j - 1
						used[i + j - 1] = true
					end
				end
			end
			if match then
				have[match.mod.group] = true
			end
			local text = list({ })
			for _, j in ipairs(lines) do text[#text + 1] = item.explicitModLines[j].line end
			mods[#mods + 1] = {
				lines = lines,
				text = text,
				id = match and match.id,
				type = match and match.mod.type,
				group = match and match.mod.group,
				tierLevel = match and match.mod.level,
			}
		end
	end
	local tradeById = category and tradeIds(category) or { }
	local best, top = { }, { }
	for modId, mod in pairs(affixes) do
		if (mod.type == "Prefix" or mod.type == "Suffix") and mod.group
			and (charLevel or not have[mod.group]) and item:GetModSpawnWeight(mod) > 0 then
			local fits
			if charLevel then
				fits = modNeed(mod) <= charLevel
			else
				fits = (mod.level or 0) <= ilvl
			end
			local current = best[mod.group]
			if fits and (not current or mod.level > current.mod.level) then
				best[mod.group] = { id = modId, mod = mod }
			end
			if charLevel and (not top[mod.group] or mod.level > top[mod.group].mod.level) then
				top[mod.group] = { id = modId, mod = mod }
			end
		end
	end
	local function option(entry, group)
		local lines = list({ })
		for _, line in ipairs(entry.mod) do
			lines[#lines + 1] = itemLib.applyRange(line, 0.5)
		end
		local ranges = list({ })
		local trade = list({ })
		for _, line in ipairs(entry.mod) do
			ranges[#ranges + 1] = line
			local id = category and tradeById[lineKey(line)]
			if id then
				local lo, hi = lineRange(line)
				trade[#trade + 1] = { id = id, min = lo and hi and math.min(lo, hi) or nil }
			end
		end
		return { id = entry.id, type = entry.mod.type, group = group, level = entry.mod.level,
			need = modNeed(entry.mod), have = have[group] or false,
			lines = lines, ranges = ranges, trade = trade }
	end
	local options = list({ })
	for group, entry in pairs(best) do
		local o = option(entry, group)
		local t = top[group]
		if t and t.id ~= entry.id then
			o.later = option(t, group)
		end
		options[#options + 1] = o
	end
	-- Groups only reachable above the character's level.
	if charLevel then
		for group, t in pairs(top) do
			if not best[group] then
				local o = option(t, group)
				o.onlyLater = true
				options[#options + 1] = o
			end
		end
	end
	table.sort(options, function(a, b) return a.id < b.id end)
	return mods, options
end

-- Every worn item a trade search can replace, with its mods matched to
-- PoB's mod table and the mods its base can still roll.
function bd_gear_mods(charLevel)
	ensureOriginal()
	local out = list({ })
	for _, slot in ipairs(build.itemsTab.orderedSlots) do
		local slotName = slot.slotName
		local _, item, tradeCategory, category = gearSlot(slotName)
		if item and not slotName:find("Swap") and slot:IsShown() and item.rarity ~= "UNIQUE" and item.rarity ~= "RELIC" then
			local mods, options = gearMods(item, category, charLevel)
			out[#out + 1] = { slot = slotName, name = item.name, base = item.baseName, rarity = item.rarity,
				itemLevel = item.itemLevel, tradeCategory = tradeCategory, mods = mods, options = options }
		end
	end
	return json.encode(out)
end

-- What a build is made of, for comparing builds: every worn item (uniques
-- too) with its level requirement and text, the main-tree nodes it has
-- allocated, and its allocated ascendancy nodes.
function bd_build_parts()
	ensureOriginal()
	local items = list({ })
	for _, slot in ipairs(build.itemsTab.orderedSlots) do
		local slotName = slot.slotName
		local _, item, tradeCategory = gearSlot(slotName)
		if item and not slotName:find("Swap") and slot:IsShown() then
			local req = item.requirements or { }
			items[#items + 1] = { slot = slotName, name = item.name, base = item.baseName,
				rarity = item.rarity, reqLevel = req.level or 0, tradeCategory = tradeCategory,
				raw = item:BuildRaw() }
		end
	end
	local nodes, ascendancy = list({ }), list({ })
	for id, node in pairs(build.spec.allocNodes) do
		if node.ascendancyName then
			if node.type ~= "AscendClassStart" and not node.isMultipleChoiceOption then
				ascendancy[#ascendancy + 1] = nodeInfo(node)
			end
		elseif isTreeCandidate(node) then
			nodes[#nodes + 1] = nodeInfo(node)
		end
	end
	table.sort(nodes, function(a, b) return a.id < b.id end)
	table.sort(ascendancy, function(a, b) return a.id < b.id end)
	return json.encode({ items = items, nodes = nodes, ascendancy = ascendancy })
end

-- The worn item in `slotName` with explicit lines `remove` taken out and
-- `add` (mod line texts) put in, as a new item.
local function swappedItem(item, remove, add)
	local copy = new("Item", item:BuildRaw())
	local drop = { }
	for _, i in ipairs(remove or { }) do drop[i] = true end
	local kept = { }
	for i, modLine in ipairs(copy.explicitModLines) do
		if not drop[i] then kept[#kept + 1] = modLine end
	end
	for _, line in ipairs(add or { }) do
		kept[#kept + 1] = { line = line }
	end
	copy.explicitModLines = kept
	copy:BuildAndParseRaw()
	return copy
end

-- Screens mod swaps on the item in `slotName` with PoB's fast calculator:
-- each swap is { remove = { line indices }, add = { lines } }. Returns, per
-- swap, PoB's summary and the swapped item's text (for an exact check with
-- bd_with_item).
function bd_screen_gear(slotName, swaps)
	beforeScreen()
	local _, item = gearSlot(slotName)
	if not item then
		error("[user] Nothing a trade search can replace is worn in " .. tostring(slotName), 0)
	end
	local calcFunc = build.calcsTab:GetMiscCalculator()
	-- The misc calculator changes nothing in the build. Full DPS is not
	-- worked out: a screen ranks by the main skill. (Its accelerated mode
	-- carries item state between calls, so it is not used for items.)
	screensOnly = screensOnly or not dirty
	local out = list({ })
	for i, swap in ipairs(swaps) do
		local copy = swappedItem(item, swap.remove, swap.add)
		out[i] = { summary = summarise(calcFunc({ repSlotName = slotName, repItem = copy })), raw = copy:BuildRaw() }
	end
	return out
end

function bd_take_log()
	local out = log
	log = { }
	return out
end
