# UI bridge v0

JSON objects pass through `initUI({send, onMessage, onLabels})`. `send` takes an object; the other functions register callbacks. Strings are plain text. Messages are event-driven unless noted; send only changed state. Labels follow ABI.md.

## Rust to UI

- Loading, on each step: `{"t":"loading","step":1,"of":4,"label":"Loading world"}`.
- HUD, at most 10 Hz: `{"t":"hud","mode":"playing","heading":0,"zone":"Landing Cove","hour":12,"weather":"Snow","fps":60,"frame_ms":16.7}`. Mode is `title` or `playing`. Heading is radians clockwise from north: `heading` where the player faces, `view` where the camera looks. The compass shows `view`.
- Map, on change at most 10 Hz: `{"t":"map","player":[0,0],"radius":100,"pois":[{"x":10,"z":20,"kind":"quest","label":"Pier"}]}`. Positions and radius are world metres; north is negative z. Kinds are `poi` (a zone centre), `person`, `creature` and `quest`, in drawing order; only the quest is listed beyond `radius`.
- Prompt: `{"t":"prompt","id":1,"verb":"Talk","label":"Mika"}`; null id closes it.
- Dialogue: `{"t":"dialogue","npc":1,"name":"Mika","role":"Student","lines":["Hello."],"choices":["Hello."]}`. NPC matches a projected label id: an open conversation uses the label of kind 2 over the speaker's head. The last choice leaves the conversation, or says goodbye once it has ended. Empty lines close it.
- Quest: `{"t":"quest","title":"First sketch","steps":["Find Mika"],"current":0}`.
- Notebook: `{"t":"notebook","cards":[],"ladder":{"math":{"tier":0,"progress":0.5}}}`. Cards follow CONTENT.md, with an additional field of math, physics or cs, `tier` (0–9), `tags` (an array of short strings) and `fading` (true once a review is due). This is the complete unlocked list. Progress is 0–1.
- Margin: `{"t":"margin","open":true,"title":"A path across","hints":["Look at the slope.","Try a straight line.","Draw from left to right."],"fit":{"kind":"line","params":[1,0],"equation":"y = x"}}`. Fit can be null. `open:false` closes. The message also carries `"coords":"sim_meters_y_up"`, `"view":{"x0","y0","x1","y1"}` (the visible rectangle, simulation metres), `"verified"` (bool) and `"result"` (null, or `{"solved","score","feedback","physical_event","trajectory":[[x,y],...]}`; the UI shows `feedback` and plays `trajectory`). `given_curves` and `fit` are `{kind,params,vertical_x,equation,points:[[x,y],...]}` with sampled `points`; `obstacles` are `[x0,y0,x1,y1]`, `targets` `[cx,cy,r]`, `points` `[x,y]`, all in simulation metres with y up, never canvas pixels. Optional, drawn when present: `"hint_level"` (0-3) and `"hint_curve"` (a curve, drawn yellow dashed). Curve params: line params `[slope,intercept]`; parabola `[a,b,c]` means y=ax²+bx+c; circle `[cx,cy,r]`; sine `[amplitude,frequency,phase,offset]`; exponential `[a,b,c]` means y=a exp(bx)+c.
- Device: `{"t":"device","open":true,"title":"Spring cart","brief":"Cart one has 3 kg.","controls":[{"id":"a","label":"Pull","min":0,"max":20,"step":0.5,"value":4,"text":"4 N"}],"readings":[{"label":"Cart one gains","text":"1.333 m/s²","met":false,"goal":"2 m/s²","value":1.333,"low":2,"high":2}],"hint_level":0,"hints_left":3,"works":false,"solved":false}`, on every change. A control with `words` is a selector, one word for each step. `met` is absent for a reading without a goal; `value`, `low` and `high` are present when a gauge makes sense, and an open side is left out. `hint` holds the newest hint. `works` means every goal is met and the hold has begun; `solved` that it lasted. `{"t":"device","open":false}` closes the panel. The page answers with `{"c":"device_set","id":"a","value":4.5}`, `{"c":"device_hint"}` and `{"c":"close"}`.
- Toast: `{"t":"toast","text":"Saved"}`.
- Settings: `{"t":"settings","quality":"auto","render_scale":1,"master":1,"music":1,"effects":1,"invert_y":false,"reduce_motion":false,"text_size":1}`. Quality is auto, low, medium or high.
- Save state: `{"t":"saved","slots":[{"slot":1,"label":"Landing Cove"}]}`. The page owns persistence, not the core: the slots come from the native shell's `/_save` API (store names `slot-1`..`slot-3`) when it answers, otherwise from the `localStorage` keys `nerd.save.slot-1`..`nerd.save.slot-3`. Each label is the `zone` name stored in that slot's blob when the blob has one, otherwise "Saved game". Empty slots are omitted. Two more entries, slots `"auto"` and `"auto-previous"` (store names `auto`, `auto-previous`), hold the autosave of the running game and the last one of the game before it; `{"c":"load","slot":"auto"}` loads one, and neither can be chosen for saving. An entry also carries `"notes"` (unlocked cards) and `"savedAt"` (milliseconds since 1970) when its blob has them. The page posts this message at startup and after each save; the core's own one-slot `saved` message never reaches the UI.
- Autosave: `{"t":"autosave"}` after every recorded encounter and on every zone change. The page reads the blob and stores it in the autosave entry; it never reaches the UI. The page also autosaves when the tab is hidden during play.
- Error: `{"t":"error","message":"Could not load the world."}`.

Examples are JSON.

The Margin message carries `"brief"` when its encounter has a scene: one or two sentences shown above the graph paper. Equations are written with at most three figures, terms that round to nothing left out.

## UI to Rust

Sent on player action: `{"c":"new_game"}`, `{"c":"interact","id":1}`, `{"c":"choose","index":0}` (zero based), `{"c":"margin_stroke","pts":[[10,20,0],[30,40,12]]}`, `{"c":"margin_undo"}`, `{"c":"margin_clear"}`, `{"c":"margin_submit"}`, `{"c":"margin_hint","level":1}` (1–3), `{"c":"setting","key":"quality","value":"high"}`, `{"c":"pause"}`, `{"c":"resume"}`, `{"c":"save","slot":1}`, `{"c":"load","slot":1}`, `{"c":"quit"}`. Stroke points `[x,y,t]` are simulation metres with y up (the coordinates of the Margin message's `view`, converted by the UI, not canvas pixels) and elapsed milliseconds since pointer down; the UI sends no stroke of fewer than three points. Handle fallback sends the same stroke. Settings keys match the settings message.

## Settings and quitting

The page owns the settings (`web/js/app/settings.js`). It keeps them between visits, sends the core the ones it uses (`quality`, `render_scale`, `sensitivity`, `invert_y`) and answers the core's own `settings` message, which carries defaults when a game starts, with the player's. `sensitivity` is the look speed, 0.2-3. A render scale of 1 lets the renderer lower the resolution by itself.

`{"c":"quit"}` goes back to the title: whatever is open closes and HUD frames carry mode `title`. Inside the native window the page posts `quit` to the window instead, which closes it.
