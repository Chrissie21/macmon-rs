# macmon-rs

macmon is a Rust terminal monitor for Intel Macs. It shows per-thread CPU usage, memory and swap, Intel and AMD GPU activity, power and temperatures, and the busiest processes. The dashboard supports light and dark themes and runs without `sudo` on the tested Intel Mac.

## Screenshots

### Dark mode

![macmon dashboard in dark mode](shots/1.png)

### Light mode

![macmon dashboard in light mode](shots/2.png)

## Install

With Rust and Apple’s Command Line Tools or Xcode installed, run:

```sh
git clone https://github.com/Chrissie21/macmon-rs.git
cd macmon-rs
cargo install --path . --locked
macmon
```

A 130 × 40 terminal is a good fit. Press `h` for keyboard shortcuts or `q` to quit.
