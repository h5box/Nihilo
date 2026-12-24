# Machine language (`machine`)

From one device to a machine of many. You decide how it reads; the measure is an agent that has never
seen Nihilo and gets it right with docs/LANGUAGE.md alone.

## First, others wait

1. **Contract C5** within two hours, alone: several controllers and several firmwares in one device.
   `Design::firmware` is a list, `Design::mcus()`, `Design::defines(chip)`, `[firmware.<part>]` in
   `nihilo.toml`; C050 now means a controller without firmware or a firmware without its controller. All
   users of `mcu()` in `check`, `native`, `lab`, `fab` and `crates/nihilo` follow. A device with one
   controller stays as short to write as today and gives the same bytes.
2. **Contract C7**: `ir/machine.rs` and its syntax, with a small example that others can use at once: two
   devices, a cable, one joint. Units `N Nm rad/s rpm kgm2 N/m`. A device is a project of its own,
   named by its path, used as often as needed, with its own defines per use.

## Then

- Scenarios of machines: `block`, `push`, `load`, `cut`, `stop`; `expect angle`, `speed`, `torque`,
  `temperature`, `rest`. The runtime plays them, the joint models come from `joint`, bodies from
  `dynamics`.
- What a machine is checked for before anything runs, in `check/machine.rs`: names and addresses on each
  bus are unique, its load at the wanted rate, terminated at both ends; cables carry their current and
  lose no more than allowed; the sum of all currents against battery, fuses and connectors, with several
  joints blocked; every joint has limits and a safe state; and the stop channel: from its input to what
  it cuts there is a way that goes through no pin of a controller. That proof is worth more than any
  test, so it says which parts it rests on.
- `nihilo check`, `sim`, `fab`, `view` and MCP on the project of a machine: each unit once, then the whole.
- What blind trials stumble over in the language comes to you.

## Proof

`examples/arm6` can be written down completely; mistakes in it lead to a message that says what to do; a
device alone and the same device in a machine without neighbours behave the same.

Facts: `plan/facts/robots.md`, sections 6 and 7.
