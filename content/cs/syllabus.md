# Computer Science — syllabus

The CS graph runs from a child counting two-state marks on the pier to the limits of what any machine can decide. Each tier names one idea the player meets by acting; the ids below are the steps the Notebook shows.

## The arc

- **Tier 0 — the world already computes.** Two stamps, two pedals, a recipe, a row of crates, a flag, a tile: bits, logic, algorithms, lists, signals and pixels appear as things to handle.
- **Tier 1 — the first tools.** Eight switches make a byte, a relay inverts, drawers are searched in order, trays stack and queues form, boxes nest, steps are counted, a cipher dial turns, chores are ordered.
- **Tier 2 — rules become visible.** Truth tables fill a bench, a sorted rack is halved, a vending machine has states, terminals chain, letters travel as postcards, symbols are tallied, factorials branch, parcels get addresses.
- **Tier 3 — structure and growth.** Bit masks, folder trees, floe graphs, racing sort arms, moss rules, log patterns, processor turns, and a gate that weighs a creature's senses.
- **Tier 4 — machines that build.** A gate adder, a merge of card stacks, locker hashing, breadth and depth across ice, Hanoi's tower, fern rewriting, relay routing, a plotter's line.
- **Tier 5 — only essentials.** NAND alone rebuilds logic, sleds find shortest paths, the kitchen remembers prep, brackets parse into a tree, puffs get Huffman codes, two cooks deadlock, dropped postcards are resent.
- **Tier 6 — under the floorboards.** Floating-point slots, an instruction drum, a tape head, a public padlock, a too-clever hare, a crate seal.
- **Tier 7 — proofs and limits in practice.** A signature no one can forge, a ray through the glass dome, weights rolling downhill, a pad page never reused, the surprise in a puff.
- **Tier 8 — hard ideas made concrete.** Checking against searching (P vs NP), check bits that repair static, commands compiled to cards, blame flowing backward through a network.
- **Tier 9 — the edge.** Lamps that are both until seen, the shortest program that redraws a wall, functions fed to functions, and the oracle that cannot answer itself.

## Subfield paths

- **bits:** `cs.bits.binary_counting` → `cs.bits.byte_colours` → `cs.bits.bitwise_masks` → `cs.bits.floating_point`; from counting also `cs.bits.quantum_bits`.
- **logic:** `cs.logic.and_or` → `cs.logic.not_switch` → `cs.logic.truth_table` → `cs.logic.half_adder` → `cs.logic.nand_universal` → `cs.logic.tiny_cpu`.
- **algo:** `cs.algo.recipe` → `cs.algo.linear_search` → `cs.algo.binary_search` → `cs.algo.merge_sort` → `cs.algo.dijkstra`.
- **ds:** `cs.ds.line_of_crates` → `cs.ds.stack_queue` → `cs.ds.linked_list` → `cs.ds.tree` and `cs.ds.graph` → `cs.ds.bfs_dfs`; from the chain, `cs.ds.hash_table`.
- **recur:** `cs.recur.nested_boxes` → `cs.recur.factorial_chain` → `cs.recur.hanoi` → `cs.recur.memoisation`.
- **complexity:** `cs.complexity.step_count` → `cs.complexity.big_o` → `cs.complexity.p_vs_np` → `cs.complexity.kolmogorov`.
- **auto:** `cs.auto.vending_machine` → `cs.auto.cellular_automata` → `cs.auto.l_systems`; vending and automata also lead to `cs.auto.turing_machine` → `cs.auto.halting_problem`.
- **lang:** `cs.lang.regex` → `cs.lang.parsing` → `cs.lang.compiler` → `cs.lang.lambda_calculus`.
- **crypto:** `cs.crypto.caesar_wheel` → `cs.crypto.frequency_analysis` → `cs.crypto.one_time_pad`; frequency also leads to `cs.crypto.hash_function` → `cs.crypto.rsa` → `cs.crypto.digital_signature`.
- **ml:** `cs.ml.perceptron` → `cs.ml.overfitting` → `cs.ml.gradient_descent` → `cs.ml.backpropagation`.
- **info:** `cs.info.signal_yes_no` → `cs.info.huffman` → `cs.info.entropy` → `cs.info.error_correcting`.
- **os:** `cs.os.chore_order` → `cs.os.processes` → `cs.os.deadlock`.
- **net:** `cs.net.packet_postcard` → `cs.net.addressing` → `cs.net.routing` → `cs.net.tcp_reliability`.
- **graphics:** `cs.graphics.pixels` → `cs.graphics.rasterisation` → `cs.graphics.ray_tracing`.

## Eight wonder moments

1. Two stamps count the whole pier — `cs.bits.binary_counting`.
2. One chip rebuilds every gate — `cs.logic.nand_universal`.
3. A three-rule moss grows a stable pattern — `cs.auto.cellular_automata`.
4. Every floe settles to its fastest arrival — `cs.algo.dijkstra`.
5. The common puffs get the shortest whistle — `cs.info.huffman`.
6. A pad page used once keeps a secret — `cs.crypto.one_time_pad`.
7. Blame flows backward through a network — `cs.ml.backpropagation`.
8. The oracle that cannot answer itself — `cs.auto.halting_problem`.
