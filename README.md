<p align="center"><img src="icon.png" width="144" height="144" alt="A half-zombie, half-skeleton face above a red and silver health bar"></p>

# dmyx's Mob Health Bars

See health, armor and recent damage above the mob you are looking at.

The red section shows current and maximum health. A lighter trail shows recent damage. The silver section appears when a mob has armor.

Under low ceilings or tree canopies, the bar stays visible at 60% opacity while you can see the mob.

## Screenshots

### Health

![A cow at full health with a red bar reading 10/10](screenshots/health.png)

### Health and armor

![A husk wearing a diamond chestplate with 20/20 health and 10 armor in the silver section](screenshots/health-and-armor.png)

### Recent damage

![The same cow at 6/10 health with a lighter red trail fading into the dark background](screenshots/recent-damage.png)

### Mob name

![A husk with its name above the health and armor bar](screenshots/mob-name-enabled.png)

## Installation

This WebAssembly mod targets Horizon for Minecraft 26.4.1. Install the built `.hmod` in your instance's `horizon-mods/` folder and enable it in the launcher.

> [!WARNING]
> **Multiplayer**
> This mod was built and tested for singleplayer only. It has not been tested in multiplayer. Some servers may prohibit health overlays or flag them through anti-cheat systems. Check the server rules before using this mod online.

## Controls

| Key | Action |
| --- | --- |
| H | Toggle health bars |
| J | Toggle mob names |

Open **Options > Mods > dmyx's Mob Health Bars > Config** to change the defaults.

| Setting | Default | Range |
| --- | --- | --- |
| Max distance (cube side) | 24 blocks | 8 to 48 |
| Crosshair tolerance | 80% | 0 to 200% |

A side length of 24 covers 12 blocks in either direction on each axis. Tolerance decreases with distance. Choose 0% to require direct aim.

## Build from source

Install [Horizon’s WebAssembly build tools](https://github.com/horizon-rust/horizon/blob/main/docs/modding/src/how-to/wasm-mods.md) for the SDK revision pinned in `Cargo.toml`. Run these commands from the repository root.

```sh
cargo horizon-mod build --wasm
cargo horizon-mod check target/horizon-mod/dmyxs_mob_health_bars.hmod
```

The build generates `mod.wasm` and updates the local manifest. Keep generated WebAssembly metadata out of source control.

## License

Licensed under the [MIT License](LICENSE).
