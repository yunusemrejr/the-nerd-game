# UI bridge v0

JSON objects pass through `initUI({send, onMessage, onLabels})`. `send` takes an object; the other functions register callbacks. Strings are plain text. Messages are event-driven unless noted; send only changed state. Labels follow ABI.md.

## Rust to UI

- Loading, on each step: `{"t":"loading","step":1,"of":4,"label":"Loading world"}`.
- HUD, at most 10 Hz: `{"t":"hud","heading":0,"zone":"Landing Cove","hour":12,"weather":"Snow","fps":60,"frame_ms":16.7}`. Heading is radians clockwise from north.
- Map, on change at most 10 Hz: `{"t":"map","player":[0,0],"radius":100,"pois":[{"x":10,"z":20,"kind":"quest","label":"Pier"}]}`. Positions and radius are world metres; north is negative z.
- Prompt: `{"t":"prompt","id":1,"verb":"Talk","label":"Mika"}`; null id closes it.
- Dialogue: `{"t":"dialogue","npc":1,"name":"Mika","role":"Student","lines":["Hello."],"choices":["Hello."]}`. NPC matches a projected label id. Empty lines close it.
- Quest: `{"t":"quest","title":"First sketch","steps":["Find Mika"],"current":0}`.
- Notebook: `{"t":"notebook","cards":[],"ladder":{"math":{"tier":0,"progress":0.5}}}`. Cards follow CONTENT.md, with an additional field of math, physics or cs. This is the complete unlocked list. Progress is 0–1.
- Margin: `{"t":"margin","open":true,"title":"A path across","hints":["Look at the slope.","Try a straight line.","Draw from left to right."],"fit":{"kind":"line","params":[1,0],"equation":"y = x"}}`. Fit can be null. `open:false` closes. Fit coordinates are CSS canvas pixels: line params `[slope,intercept]`; parabola `[a,b,c]` means y=ax²+bx+c; circle `[cx,cy,r]`; sine `[amplitude,frequency,phase,offset]`; exponential `[a,b,c]` means y=a exp(bx)+c.
- Toast: `{"t":"toast","text":"Saved"}`.
- Settings: `{"t":"settings","quality":"auto","render_scale":1,"master":1,"music":1,"effects":1,"invert_y":false,"reduce_motion":false,"text_size":1}`. Quality is auto, low, medium or high.
- Save state: `{"t":"saved","slots":[{"slot":1,"label":"Landing Cove"}]}`. Missing slots are empty.
- Error: `{"t":"error","message":"Could not load the world."}`.

Examples are JSON.

## UI to Rust

Sent on player action: `{"c":"new_game"}`, `{"c":"interact","id":1}`, `{"c":"choose","index":0}` (zero based), `{"c":"margin_stroke","pts":[[10,20,0],[30,40,12]]}`, `{"c":"margin_undo"}`, `{"c":"margin_clear"}`, `{"c":"margin_submit"}`, `{"c":"margin_hint","level":1}` (1–3), `{"c":"setting","key":"quality","value":"high"}`, `{"c":"pause"}`, `{"c":"resume"}`, `{"c":"save","slot":1}`, `{"c":"load","slot":1}`, `{"c":"quit"}`. Points are canvas CSS pixels and elapsed milliseconds since pointer down. Handle fallback sends the same stroke. Settings keys match the settings message.
