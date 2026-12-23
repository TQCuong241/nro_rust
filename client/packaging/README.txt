Ngọc Rồng Chill - Portable / Empty Cache

Open cuongbro-client.exe. No Unity project, server data directory, Cargo or Rust toolchain
is required on the player's computer. A running game server is required.

The executable contains the original login UI, Inter, backgrounds, creation rooms, audio effects/music,
and fallback artwork for special skills, legacy bosses and classic mounts.
On the first connection it downloads res from the game server before logging in.
Later launches reuse the validated versioned cache. Icons, background objects,
map grids and game tables arrive through the original server protocol.

The default endpoint is 127.0.0.1:14445. Use the login server configuration to
select a different endpoint. --width 1280 --height 720 and --zoom 2 are optional.

The client creates rms_cache beside the launcher. Never share that directory:
remembered account credentials are currently stored in plaintext. The distributed
ZIP includes no account credentials and no downloaded res.
