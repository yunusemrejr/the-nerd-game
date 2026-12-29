# Goal registry

Coordinates and parameters are supplied by each encounter. Margin curves are drawn in canvas coordinates; physical trajectories use the encounter's simulation coordinates. The criteria below define the intended behavior of each goal.

| Goal | Category | Accepted curves | Parameters | Physical failure feedback | Pass criteria |
| --- | --- | --- | --- | --- | --- |
| `target_hit` | Projectile | Parabola | launch, gravity, target, tolerance | Projectile misses the target | Trajectory reaches target tolerance |
| `obstacle_arc` | Projectile | Parabola | launch, gravity, obstacle, target | Projectile strikes obstacle or misses target | Clears obstacle and reaches target |
| `bridge_cross` | Mechanics | Line, parabola | endpoints, gravity, friction | Puck falls or stops short | Puck reaches far side |
| `ramp_climb` | Mechanics | Line, parabola | launch speed, gravity, friction, target | Sled slides back | Sled reaches target |
| `bounce_bank` | Mechanics | Line, parabola | launch velocity, restitution, target | Puck rebounds away from target | Rebound reaches target |
| `orbit_stable` | Gravity | Circle | center, gravity, initial velocity, tolerance | Body escapes or falls inward | Body stays within orbit bounds for the required duration |
| `slingshot_capture` | Gravity | Circle, parabola | gravity, launch velocity, capture region | Body escapes or misses capture region | Body enters capture region with bounded orbit |
| `wave_cancel` | Waves | Sine | source amplitude, frequency, phase, tolerance | Residual wave remains | Superposition stays within cancellation tolerance |
| `wave_resonate` | Waves | Sine | source frequency, phase, amplitude | Oscillation remains weak | Response reaches the resonance threshold |
| `fourier_match` | Waves | Sine | target signal, sample interval, tolerance | Waveform differs from target | Sampled waveform error is within tolerance |
| `decay_match` | Functions | Exponential | initial value, decay rate, samples, tolerance | Trace drifts from measurements | Sampled decay error is within tolerance |
| `growth_cap` | Functions | Exponential | initial value, rate, cap, tolerance | Trace overshoots or falls short of cap | Growth trace approaches cap within tolerance |
| `creature_law_match` | Creature | Sine, circle, parabola | species, observed motion, tolerance | Creature's movement falls out of step | Curve matches observed motion within tolerance |
| `linear_classify` | Computer science | Line | labelled points, margin | Points fall on wrong side of separator | All points are classified with required margin |
| `minima_reach` | Computer science | Parabola | starting point, learning rate, valley, tolerance | Descent stalls or overshoots | Descent reaches the minimum within tolerance |
| `path_connect` | Computer science | Line, parabola, sine | waypoints, obstacles, tolerance | Path misses a waypoint or hits an obstacle | Path connects all waypoints without collision |
| `dialogue_resolve` | Dialogue | None | dialogue state, choices | Conversation remains unresolved | Required dialogue state is reached |
| `device_calibrate` | Device | None | the model in `devices*.json`: controls, laws, goals | The meters show what the settings do | Every reading with a goal meets it for one second |
| `explore_reach` | Exploration | None | destination, radius | Destination remains out of reach | Player reaches the destination radius |
