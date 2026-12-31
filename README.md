<p align="center"><img src="crates/shipdock/assets/logo.png" width="560" alt="NeuGI ShipDock"></p>

<p align="center"><b>2.6 MB peak memory. Jailed argv, scrubbed env, no network by default.</b></p>

<p align="center">Part of the NeuGI ship ecosystem. <a href="https://neugi.com">neugi.com</a></p>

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

Part of the NeuGI ship ecosystem: private, local-first Indonesian AI
that runs on the hardware people already own. Data stays in the
building.

Built by NeuGI, Jakarta, since July 2025. Founder/CEO: Rangga Prayoga
Hermawan, rangga@neugi.com. More at [neugi.com](https://neugi.com).
Identity: navy `#070d1f`, orange `#ff7a1a`, bone `#f5f0e6`.
