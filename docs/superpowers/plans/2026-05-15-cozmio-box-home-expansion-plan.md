# Cozmio Box 首页扩展实施计划

Date: 2026-05-15
Status: decision-complete Tier 2 plan
Scope: upgrade `cozmio-box-display` from a status-monitor kiosk into a content-first hardware home page with desktop-style hero character, without changing IPC / WebSocket / deployment foundations
Spec: `docs/superpowers/specs/2026-05-15-cozmio-box-home-expansion-design.md`

---

## Current Truth

### Flywheel context

- `claude-progress.txt`: exists; Box Display kiosk implementation is complete at transport/render foundation level, but homepage visuals are still only a warm-paper adaptation of the old workstation/status composition.
- `feature_list.json`: exists; Box Display feature has been recorded as implemented at compile-check level.
- `verification/last_result.json`: exists but unrelated to Box Display; latest file is a blocked live product proof for another feature. There is no Box Display UI validation artifact yet.
- Spec exists: `docs/superpowers/specs/2026-05-15-cozmio-box-home-expansion-design.md`.

### Working tree truth

Current uncommitted changes unrelated to this plan already exist in `web/`:
- `web/api/src/services/email.ts`
- `web/src/app/use/login/page.tsx`
- `web/src/app/use/tasks/new/page.tsx`
- `web/src/components/auth/AuthGuard.tsx`
- `web/src/components/use/InputBox.tsx`
- `web/src/components/use/Sidebar.tsx`

Plan work must not touch those files.

Also present:
- `docs/superpowers/specs/2026-05-15-cozmio-box-home-expansion-design.md` (new spec)
- `.claude/worktrees/` (untracked)

### Current Box Display code truth

#### Transport / state layer

`cozmio/cozmio-box-display/src/state.rs`

Current `DisplayState` contains only transport facts:
- `worker_status`
- `model_status`
- `current_inference`
- `last_inference`
- `last_heartbeat_ts`
- `connected`

This is enough for homepage expansion. No protocol change is required.

#### Page shell

`cozmio/cozmio-box-display/static/index.html`

Current HTML is still a minimal shell:
- `kiosk-header`
- `kiosk-body`
- empty-state text: `正在等待 Box Worker 连接...`

The HTML does not yet define homepage-specific regions. All real UI is injected by JS.

#### State transformation

`cozmio/cozmio-box-display/static/main.js`

Current `applyState(displayState)` transforms `DisplayState` into a desktop-workstation-like state object for `StatusPanel.js`.

Important current behavior:
- `agentState` is derived from `connected` and `worker_status.status`
- `windowInfo.title` is derived from `current_inference.context_preview`
- `lastJudgment` is synthesized from `last_inference`
- `relayExecution` is synthesized from `last_inference`
- `inferenceSource` is synthesized from `model_status.runtime_status`

This means the kiosk UI is currently pretending to be a reduced desktop workstation.

#### UI composition

`cozmio/cozmio-box-display/static/components/StatusPanel.js`

Current render path is still workstation/status oriented:
- `renderWorkstationHero()`
- `renderExecutionPresence()`
- `renderCurrentHandoff()`
- detail cards: `运行状态`, `最近推理`, `当前任务`, `结果`

This file is the main implementation surface for homepage expansion.

#### Character / presence logic

`cozmio/cozmio-box-display/static/components/PresenceModel.js`

Current file already provides reusable logic for:
- `buildExecutionPresence()`
- `agentVisualState()`
- `agentImageForVisualState()`
- `presenceStatusLabel()`
- `presenceToneClass()`
- `pickPrimaryTarget()`

Current asset path is already correct for kiosk:
- `/assets/agent-states/agent-${visualState}.png`

This file should remain the source of truth for character visual-state selection; homepage code should consume it, not fork it.

#### CSS truth

`cozmio/cozmio-box-display/static/styles.css`

Current CSS is a warm-paper adaptation of desktop workstation/status CSS. It still defines and supports:
- `.workstation-hero`
- `.presence-grid`
- `.module-card`
- `.monitor-*`
- `.handoff-card`

This is enough as a token library, but not as the final homepage structure. The implementation must add homepage-specific classes rather than overloading everything into workstation names.

### User-approved direction

Locked decisions from brainstorming + spec:
- Homepage is **not** a console.
- Homepage is **not** a pure status monitor.
- Use the desktop app's main agent character as the primary visual object.
- Merge the desktop atmosphere with a content-home information architecture.
- Real Raspberry Pi deployment / boot / Chromium / cross-compilation are explicitly out of scope for this plan.

---

## Goal lock

Implement a new kiosk homepage that:
1. makes the desktop agent sprite the visual center,
2. makes content the first readable object,
3. demotes status to lightweight support cards,
4. still reflects the four homepage states (idle / active / alert / offline),
5. preserves the existing `DisplayState` protocol and server code.

---

## Implementation Shape

### Files that WILL be changed

1. `cozmio/cozmio-box-display/static/index.html`
2. `cozmio/cozmio-box-display/static/main.js`
3. `cozmio/cozmio-box-display/static/components/StatusPanel.js`
4. `cozmio/cozmio-box-display/static/components/PresenceModel.js`
5. `cozmio/cozmio-box-display/static/styles.css`
6. `claude-progress.txt`
7. `feature_list.json`
8. `verification/last_verification.json` or `verification/last_result.json` (use the repo's current active verification filename consistently when recording this work)

### Files that will NOT be changed

Do not change:
- `cozmio/cozmio-box-display/src/*.rs`
- `cozmio/cozmio-box-worker/src/*.rs`
- `cozmio/cozmio-box-display/deployment/*`
- `cozmio/cozmio-box-display/scripts/deploy.sh`
- any `web/` file

### Required structural decision

Do **not** keep using `StatusPanel.js` as a “desktop panel with renamed labels”.

Instead, turn it into a homepage renderer with explicit sections:
- hero section
- primary content card
- secondary content area
- lightweight status area
- footer rail

The file can keep the name `StatusPanel.js` to minimize file churn, but the render structure inside must become homepage-first.

### Required state-shape decision

Do **not** add fields to Rust `DisplayState`.

Instead, add a **frontend-only derived view model** in `main.js`:
- one function to derive homepage semantic state from transport facts
- one function to convert that semantic state into the render payload consumed by `StatusPanel.js`

This avoids protocol churn and keeps semantic interpretation at the UI layer.

---

## Data mapping lock

### Source facts available now

From `DisplayState` we have:
- worker transport state
- model runtime state
- active inference request
- last completed inference result
- heartbeat recency
- websocket/display connection state

### Derived homepage states

Create one frontend function in `main.js`:

```js
function deriveHomepageState(displayState) => {
  uiState,           // 'idle' | 'active' | 'alert' | 'offline'
  visualState,       // existing agent visual state token
  heroTitle,
  heroSummary,
  primaryCard,
  secondaryCards,
  statusCards,
  footerItems,
  presence,
  rawFacts
}
```

This function must be the single place where homepage meaning is derived.

### Four required UI states mapping

#### 1. Idle homepage

Condition:
- `connected === true`
- worker online or available
- no `current_inference`
- no degraded / error signal from latest result

Result:
- `uiState = 'idle'`
- character visual state: `monitoring` if service is online, otherwise `idle`
- hero title: calm standby wording
- primary card: welcome / today / waiting-for-content wording
- status cards: light “设备在线 / 模型已就绪 / 暂无异常”

#### 2. Active homepage

Condition:
- `current_inference != null`

Result:
- `uiState = 'active'`
- character visual state: `analyzing` or `executing` using existing `agentVisualState()`
- hero title: currently working wording
- primary card content uses `current_inference.context_preview`
- secondary cards surface current activity and the most recent useful summary

#### 3. Alert homepage

Condition: any of these
- `last_inference.success === false`
- worker status equals `error`
- model runtime status equals `error`
- frontend connection is up but facts imply degraded behavior

Result:
- `uiState = 'alert'`
- character visual state: `error` or `confirm` only if a true attention state exists
- primary card turns into the thing needing attention
- one status/support card becomes the high-priority reminder card
- page still preserves homepage composition, not debug composition

#### 4. Offline homepage

Condition: any of these
- `connected === false`
- worker status absent for initial load
- worker not online and no usable heartbeat freshness

Result:
- `uiState = 'offline'`
- character visual state: `offline`
- hero copy says the device is temporarily unavailable in product language
- primary card becomes offline / waiting explanation
- secondary cards become sparse placeholders, not broken-console empties

### Heartbeat freshness rule

Use `last_heartbeat_ts` only as a supportive fact.

Decision:
- do not invent a new backend timeout mechanism in this plan.
- on the frontend, treat heartbeat older than 90s as degraded context for copy only.
- do not block rendering or force hard offline solely on heartbeat age if `connected` is still true.

Reason:
- keeps protocol unchanged and avoids hiding the page behind an aggressive synthetic failure mode.

---

## Key Path Tracing

### Current call chain

`ipc_client.rs`
→ updates `DisplayState`
→ `AppState::update_and_broadcast()` serializes JSON
→ browser WebSocket receives JSON in `static/main.js`
→ `applyState(displayState)` synthesizes desktop-like state
→ `updateStatusPanel(panel, state)`
→ `StatusPanel.js` renders workstation-style HTML

### Target call chain after this plan

`ipc_client.rs`
→ `DisplayState` unchanged
→ WebSocket JSON unchanged
→ `main.js: deriveHomepageState(displayState)` creates homepage semantic payload
→ `StatusPanel.js: updateHomepage(panel, homepageState)` renders homepage-first layout
→ `PresenceModel.js` remains the shared source for character/presence status computation

### Decision lock for this call chain

- No Rust transport changes.
- No server route changes.
- No websocket schema changes.
- All homepage meaning lives between `main.js` and `StatusPanel.js`.

---

## RP Breakdown

### RP-1: Introduce homepage semantic state adapter

#### Purpose

Stop treating Box Display as a reduced desktop workstation by creating a dedicated homepage derivation layer.

#### Files

- `cozmio/cozmio-box-display/static/main.js`

#### Changes

1. Keep WebSocket connection logic unchanged.
2. Replace the current direct “desktop state” synthesis with two functions:
   - `deriveHomepageState(displayState)`
   - `applyHomepageState(homepageState)` or equivalent
3. Preserve the initial `panel = createKioskPanel()` pattern.
4. Pass the derived homepage object into `updateStatusPanel()`.
5. Keep raw facts attached under a stable key like `rawFacts` so UI rendering can still access precise values without recomputing from global state.

#### Required output shape

The object passed into `StatusPanel.js` must contain at least:
- `uiState`
- `visualState`
- `connectionLabel`
- `hero`
- `primaryCard`
- `secondaryCards`
- `statusCards`
- `footerItems`
- `presence`
- `rawFacts`

#### Acceptance

- `main.js` no longer builds desktop-specific keys like fake `relayExecution` as the primary UI contract.
- Homepage decisions are centralized in one derivation function.
- No backend file must change for this RP.

---

### RP-2: Rebuild `StatusPanel.js` into homepage renderer

#### Purpose

Change the kiosk render tree from workstation/status details to content-homepage composition.

#### Files

- `cozmio/cozmio-box-display/static/components/StatusPanel.js`

#### Changes

1. Keep public exports:
   - `createKioskPanel()`
   - `updateStatusPanel(panel, state)`

2. Inside the file, rename internal intent from “panel/status” to homepage sections.
3. Replace the current `renderPanel()` structure with this exact order:
   - `renderHomeHero(state)`
   - `renderPrimaryCard(state)`
   - `renderSecondaryCards(state)`
   - `renderStatusRail(state)`
   - `renderFooterRail(state)`

4. Remove homepage-first dependence on these old desktop blocks:
   - `renderExecutionPresence()` as a primary section
   - `renderCurrentHandoff()` as a hero-adjacent core block
   - multiple large `module-card` detail stacks as the default home layout

5. Keep presence cards only if they are demoted into a secondary or status-support section.
6. Keep `buildPanelSignature()` but rewrite it to fingerprint homepage payload fields instead of desktop workstation fields.
7. Continue using `requestAnimationFrame` render batching.

#### Hard constraints

- Do not render a top-level title like `详情` on the homepage.
- Do not render four large “运行状态 / 最近推理 / 当前任务 / 结果” cards as the primary structure.
- Do not keep `Relay 会话` / `最近进展` as homepage-center language.

#### Acceptance

- HTML output clearly matches the six-layer information architecture from the spec.
- The first visible block after header is the character-centered hero, not a status card.
- The home page reads like a product home, not a developer console.

---

### RP-3: Lock the hero around the desktop main character

#### Purpose

Make the desktop agent sprite the homepage primary user object.

#### Files

- `cozmio/cozmio-box-display/static/components/StatusPanel.js`
- `cozmio/cozmio-box-display/static/components/PresenceModel.js`
- `cozmio/cozmio-box-display/static/assets/agent-states/*` (read-only use; no new asset required unless a missing state is discovered)

#### Changes

1. Keep using `agentVisualState()` and `agentImageForVisualState()` from `PresenceModel.js`.
2. Do not add a second independent visual-state mapping inside `StatusPanel.js`.
3. Hero layout must place the sprite as the primary visual object, larger than status icons and badges.
4. Hero copy must pair the sprite with:
   - a headline
   - a supportive summary paragraph
   - 2–3 lightweight chips max

#### PresenceModel adjustments

`PresenceModel.js` should only be touched if needed for better Box wording, not for architectural changes.

Allowed edits:
- improve summary copy generation
- refine detail labels for Box Worker / model runtime / inference result
- expose one helper returning a homepage-friendly primary target if the renderer needs it

Forbidden edits:
- changing asset path contract
- changing core status priority ordering unless the current ordering provably breaks homepage state selection

#### Acceptance

- Hero always shows one agent sprite.
- Sprite changes with real state using existing visual-state logic.
- Hero does not look like a workstation diagnostics banner.

---

### RP-4: Add homepage-specific CSS instead of overloading workstation CSS

#### Purpose

Move from workstation styling to a device home-page layout while keeping warm-paper tokens.

#### Files

- `cozmio/cozmio-box-display/static/styles.css`

#### Changes

Add new homepage class groups instead of forcing everything through existing names:
- `.home-shell`
- `.home-hero`
- `.home-hero-media`
- `.home-hero-copy`
- `.home-primary-card`
- `.home-secondary-grid`
- `.home-secondary-card`
- `.home-status-rail`
- `.home-status-card`
- `.home-footer-rail`
- `.home-footer-chip`
- state modifiers such as `[data-ui-state="idle"]`, `[data-ui-state="active"]`, `[data-ui-state="alert"]`, `[data-ui-state="offline"]`

#### CSS decisions

1. Preserve current warm-paper palette as the default token set.
2. Increase hero spacing and roundness compared with current workstation blocks.
3. Reduce the density of borders and stacked technical cells.
4. Keep technical mono text only where raw values truly remain visible.
5. Keep the existing sprite animation keyframes and reuse them in the new hero if possible.
6. For alert state, raise emphasis through one reminder/support card and mild accenting, not through turning the whole page into an error dashboard.

#### Cleanup decisions

- Existing `.module-card`, `.monitor-*`, `.handoff-card`, `.presence-grid` rules may remain if still reused in secondary/status areas.
- Do not delete them unless they become provably dead in the same patch.
- Homepage must stop depending on them as the primary top-level structure.

#### Acceptance

- CSS class names reflect homepage intent.
- Visual hierarchy matches spec: hero > primary content > secondary content > status > footer.
- The page no longer reads as a stack of diagnostic modules.

---

### RP-5: Redefine copy and placeholders into product-language homepage content

#### Purpose

Remove debug/console phrasing from the kiosk home and give every state a product-language default.

#### Files

- `cozmio/cozmio-box-display/static/index.html`
- `cozmio/cozmio-box-display/static/main.js`
- `cozmio/cozmio-box-display/static/components/StatusPanel.js`
- optionally `PresenceModel.js` if shared summaries need wording changes

#### Copy decisions

Initial empty shell text in `index.html` must stop being the only user-facing waiting text.

Required homepage copy families:

1. Idle
- welcoming / calm / ready
- no words like `推理结果`, `Relay 会话`, `详情` as homepage headings

2. Active
- describe what the device is currently handling in natural language
- can use `正在处理`, `当前进行中`, `刚刚开始` style phrasing

3. Alert
- say what needs attention in concise product language
- avoid raw logs as the main sentence

4. Offline
- use waiting / temporarily unavailable / trying to reconnect wording
- avoid terminal-like error presentation

#### Heading decisions

Use homepage content headings such as:
- `今天的首页`
- `现在在做什么`
- `最近发生`
- `值得关注`
- `设备状态`
- `底部信息`

Do not use these as primary homepage headings:
- `最近推理`
- `当前任务`
- `结果`
- `Relay 会话`
- `详情`

#### Acceptance

- First screen copy reads like a device home, not a dev panel.
- Empty / offline / active / alert all have explicit homepage copy.

---

### RP-6: Keep status truthful while demoting it visually

#### Purpose

Ensure the homepage still conveys operational truth without regressing into a monitor wall.

#### Files

- `cozmio/cozmio-box-display/static/main.js`
- `cozmio/cozmio-box-display/static/components/StatusPanel.js`
- optionally `PresenceModel.js`

#### Required status cards

Render exactly three lightweight status-support cards in the first implementation:
1. `设备状态`
2. `模型状态`
3. `最近结果` or `提醒` depending on `uiState`

#### Card content decisions

- `设备状态` uses worker/connection truth
- `模型状态` uses `model_status.runtime_status`
- third card is state-dependent:
  - idle: `最近结果`
  - active: `当前进行中`
  - alert: `需要注意`
  - offline: `连接说明`

#### Forbidden behavior

- Do not render a large technical log block by default.
- Do not render raw `output_preview` as the page centerpiece.
- Do not render more than one raw text block on the homepage.

#### Acceptance

- Status remains visible and useful.
- It is visually secondary to the hero and content areas.

---

### RP-7: Verification and flywheel closeout for homepage work

#### Purpose

Close the repo flywheel properly for this UI/homepage iteration.

#### Files / artifacts

- `verification/last_verification.json` or `verification/last_result.json` (choose the file the repo currently treats as canonical for this session and be consistent)
- `feature_list.json`
- `claude-progress.txt`

#### Required verification commands

Minimum verification for this implementation:
1. `cargo check --manifest-path D:/C_Projects/Agent/cozmio/cozmio/Cargo.toml -p cozmio-box-display`
2. `node --check D:/C_Projects/Agent/cozmio/cozmio/cozmio-box-display/static/main.js`
3. `node --check D:/C_Projects/Agent/cozmio/cozmio/cozmio-box-display/static/components/StatusPanel.js`
4. `node --check D:/C_Projects/Agent/cozmio/cozmio/cozmio-box-display/static/components/PresenceModel.js`

If a local HTML rendering check is feasible without changing scope, also validate the served page manually or via browser automation; otherwise explicitly record that visual behavior is not fully observed.

#### Verification record requirements

Record:
- commands run
- pass/fail result
- what was and was not visually verified
- remaining risks

#### Feature state update

Update `feature_list.json` entry for `BOX-DISPLAY` to reflect the new homepage/home-screen scope, not only the initial kiosk runtime scope.

#### Progress handoff update

Append to `claude-progress.txt`:
- homepage expansion completed items
- verification evidence
- remaining risks (especially no Raspberry Pi real-hardware proof yet)
- next handoff pointing to the separate deployment/real-device plan

#### Acceptance

- Implementation is not claimed complete without verification evidence.
- Repo state files reflect the new homepage phase truth.

---

## Risk → Detection mapping

| Risk | Detection |
|---|---|
| Homepage still looks like a console because old desktop card composition survives | Rendered HTML/CSS still has top-level `详情` + large module-card stack as first-class layout; visual review fails |
| Agent sprite becomes decorative instead of primary | Hero renders sprite smaller than content/support cards or below fold; screenshot/manual review catches it |
| UI state mapping is inconsistent | Simulated states from real `DisplayState` facts produce wrong `uiState`; unit-like dev logging/manual scenario checks catch it |
| Protocol churn leaks into backend | `state.rs` / Rust transport files changed unnecessarily; code review catches it |
| Alert/offline wording regresses into debug output | Homepage headings or body text expose raw technical labels/log-like language; copy review catches it |
| PresenceModel forks logic incorrectly | New visual-state logic appears outside `PresenceModel.js`; code review catches duplicate mapping |
| Existing web changes get accidentally mixed into this work | `git status` after implementation shows modified `web/` files staged or changed; must be excluded |
| Verification is incomplete | no `node --check` / `cargo check` / verification artifact recorded; completion policy blocks finish |

---

## 口子词扫描清单

Before starting implementation, scan the patch and remove these escape hatches:

- “后面再优化” if it hides a current structural decision
- “先复用旧结构” if it leaves homepage architecture ambiguous
- “暂时” for core homepage hierarchy
- “可以考虑” in required file-level decisions
- “看情况” for the four UI state mappings
- “如果需要再改协议” in this plan (protocol change is explicitly not needed)
- “可能做成” for hero/content/status/footer structure

Allowed only in explicit out-of-scope notes:
- Raspberry Pi real-hardware validation
- deployment/boot/autostart chain
- ARM cross-compilation verification

---

## Self-review checklist

### A. Current-truth check
- [x] Plan is based on actual `cozmio-box-display` files, not only the spec.
- [x] Current `main.js` / `StatusPanel.js` / `PresenceModel.js` behavior is traced.
- [x] Existing unrelated `web/` dirty files are called out explicitly.

### B. Decision-entropy check
- [x] UI state mapping is fully locked.
- [x] File ownership is explicit.
- [x] Backend protocol decision is locked to “no change”.

### C. Semantic-boundary check
- [x] Transport facts stay in Rust `DisplayState`.
- [x] Homepage meaning is derived in frontend UI layer.
- [x] Code does not invent new intent-bearing backend fields.

### D. Visual-product check
- [x] Primary user object is explicit: hero sprite + primary content card.
- [x] Console-like headings/sections are explicitly forbidden.
- [x] Warm-paper / desktop character continuity is preserved.

### E. Verification check
- [x] Minimum compile/syntax verification is defined.
- [x] Need for visual evidence is acknowledged.
- [x] Flywheel closeout files are included.

### F. Scope check
- [x] This plan excludes Raspberry Pi deployment/boot/autostart/cross-compilation.
- [x] This plan does not touch `web/`.
- [x] This plan stays within homepage expansion + visual alignment.

---

## Implementation order

Execute in this order only:
1. RP-1 homepage semantic adapter in `main.js`
2. RP-2 homepage renderer reshape in `StatusPanel.js`
3. RP-3 hero/character lock using existing `PresenceModel.js`
4. RP-4 homepage CSS classes and hierarchy in `styles.css`
5. RP-5 homepage copy pass across shell + renderer
6. RP-6 status demotion without truth loss
7. RP-7 verification + flywheel updates

Do not start from CSS first. The semantic adapter and render structure must be locked before visual polish.

---

## Next skill handoff

After this plan is approved, preferred next step:
- **single-session implementation**: directly execute RP-1 → RP-7 and validate with verification-before-completion
- **if parallelizing UI work**: use subagent-driven-development only if one subagent owns renderer/CSS and another owns verification/closeout without overlapping the same files
