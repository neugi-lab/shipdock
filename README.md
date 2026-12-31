<p align="center"><img src="crates/shipdock/assets/logo.png" width="560" alt="NeuGI ShipDock"></p>

# NeuGI ShipDock

The safe dock where MotherShip agents run code. Jailed argv, scrubbed env, no network by default, honest tiers.

Part of the [NeuGI MotherShip Rust ecosystem](https://github.com/neugi-lab/ship-ecosystem).
Works alone, integrates totally and optionally:
[contract](https://github.com/neugi-lab/ship-ecosystem/blob/main/docs/MOTHERSHIP.md).

```bash
cargo build --release
./target/release/shipdock doctor
```

Measured 30 Dec 2026: 2.6 MB peak RSS, bwrap+netns jail proven, timeout and secret scrub in tests. Full record:
[MEASURED.json](MEASURED.json).
