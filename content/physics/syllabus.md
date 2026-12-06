# Physics syllabus

Physics on Kelvin Island begins with what the player can see from the pier: where a thing is, how fast it moves, what falls, what floats, what feels warm. Every tier below adds one way of accounting for that same world, until the last tiers explain why the accounting works at all. Each line names the concept ids in `content/physics/concepts.json`.

## The arc

- **Tier 0, noticing:** position, speed, weight, buoyancy, temperature, ripples. One action, one comparison, one number.
- **Tier 1, arrows and pushes:** velocity, acceleration, inertia, free fall, heat flow, pressure, work, straight-line light. Motion gets a direction; heat gets a destination.
- **Tier 2, rules for forces:** projectile arcs, Newton's second and third laws, friction, kinetic and potential energy, springs, flow through a hose.
- **Tier 3, bookkeeping:** conservation of energy, power, momentum, collisions, torque, orbits, reflection, conduction. The world starts to balance its books.
- **Tier 4, turning and spreading:** circular motion, angular momentum, Kepler's ellipses, escape velocity, harmonic motion, superposition, refraction, electric charge.
- **Tier 5, resonance and rays:** driven resonance, standing waves, lenses, interference, entropy, Ohm's law, magnetism. Oscillation becomes a tool and light becomes a measurement.
- **Tier 6, many parts:** Doppler shift, ideal gas, drag and terminal speed, series and parallel circuits, induction, Boltzmann's counting.
- **Tier 7, fields and clocks:** Maxwell's electromagnetic wave, time dilation, the Lorentz force, coupled oscillators, the gyroscope. Local rules become fields.
- **Tier 8, curved and quantised:** mass as energy, the photoelectric effect, wave-particle duality, general relativity. Two revolutions meet.
- **Tier 9, principles:** uncertainty, the Schrodinger wave, least action, Noether's theorem. The laws come from symmetry and probability.

Nine concepts name a math prerequisite, drawing on eight math ideas: vectors, quadratics, area, the unit circle, similar triangles, logarithms, the derivative and the integral. The notebook links the two graphs, so each physics idea points back to the math it uses.

## Paths by sub-field

- **kin:** `phys.kin.position` -> `phys.kin.speed` -> `phys.kin.velocity` -> `phys.kin.acceleration` -> `phys.kin.projectile`
- **dyn:** `phys.dyn.inertia` -> `phys.dyn.newton_second` -> `phys.dyn.newton_third` -> `phys.dyn.friction` -> `phys.dyn.momentum` -> `phys.dyn.collisions` -> `phys.dyn.least_action` -> `phys.dyn.noether`
- **energy:** `phys.energy.work` -> `phys.energy.kinetic` -> `phys.energy.potential` -> `phys.energy.conservation` -> `phys.energy.power`
- **rot:** `phys.rot.torque` -> `phys.rot.circular_motion` -> `phys.rot.angular_momentum` -> `phys.rot.gyroscope`
- **grav:** `phys.grav.weight` -> `phys.grav.free_fall` -> `phys.grav.orbit` -> `phys.grav.kepler` -> `phys.grav.escape_velocity` -> `phys.grav.general_relativity`
- **osc:** `phys.osc.hooke` -> `phys.osc.shm` -> `phys.osc.resonance` -> `phys.osc.coupled_modes`
- **wave:** `phys.wave.ripples` -> `phys.wave.superposition` -> `phys.wave.standing` -> `phys.wave.doppler`
- **optics:** `phys.optics.shadows` -> `phys.optics.reflection` -> `phys.optics.refraction` -> `phys.optics.lens` -> `phys.optics.interference` -> `phys.optics.maxwell`
- **thermo:** `phys.thermo.temperature` -> `phys.thermo.heat_flow` -> `phys.thermo.conduction` -> `phys.thermo.entropy` -> `phys.thermo.ideal_gas` -> `phys.thermo.boltzmann`
- **fluid:** `phys.fluid.buoyancy` -> `phys.fluid.pressure` -> `phys.fluid.flow` -> `phys.fluid.drag`
- **elec:** `phys.elec.charge` -> `phys.elec.ohm` -> `phys.elec.circuits`
- **mag:** `phys.mag.magnetism` -> `phys.mag.induction` -> `phys.mag.lorentz`
- **rel:** `phys.rel.time_dilation` -> `phys.rel.mass_energy`
- **quantum:** `phys.quantum.photoelectric` -> `phys.quantum.wave_particle` -> `phys.quantum.uncertainty` -> `phys.quantum.schrodinger`

## Eight wonder moments

- **One splash, no weight:** the hammer and the feather land together in the pier's vacuum tube (`phys.grav.free_fall`).
- **Missing the island:** a snowball thrown from the dome curves past the horizon and keeps falling (`phys.grav.orbit`).
- **The elk's beat:** a Pendulum-elk's antlers and a tapped log build an enormous swing (`phys.osc.resonance`).
- **The horn in the fog:** a supply boat's pitch drops exactly as it passes (`phys.wave.doppler`).
- **A spark that speaks:** a spark gap on the bench makes a radio crackle across the room (`phys.optics.maxwell`).
- **Colour from nothing:** two pressed greenhouse panes grow bands that crawl as they tilt (`phys.optics.interference`).
- **The clock that drifts:** the Annex GPS clock and a bench clock disagree by the end of a day (`phys.rel.time_dilation`).
- **One electron at a time:** single electrons land as stripes on the Archive wall (`phys.quantum.wave_particle`).
