<img src="docs/img/logo-256.png" width="96" alt="Dustbench logo">

# Dustbench

A Windows workbench for [DUST](https://www.dust.polimi.it), the open-source mid-fidelity aerodynamic solver from Politecnico di Milano. Dustbench builds DUST's input files from forms, runs `dust_pre`, `dust` and `dust_post`, shows the run while it happens, and turns the results into loads, polars and stability numbers.

Dustbench is an independent front end. It is not part of DUST and is not affiliated with its authors.

![The Run page during a run: load histories, convergence, the flow in 3D and the solver log](docs/img/run.png)

The pictures on this page were made with the built-in demo solver, so the numbers in them are synthetic.

Guide: <https://bennygodwinm.github.io/dustbench/USER_GUIDE.html>

## What it does

| Area | What you get |
|---|---|
| Model set-up | Parametric components (panels, vortex lattice, lifting lines) with a live 3D mesh preview; mesh-file components; reference frames with prescribed motion and rotors; every solver option, with only non-default values written |
| Running | DUST inside WSL, native executables, or a built-in demo; live log, progress and time estimate, load history, convergence curve, live 3D view; stop at any time |
| Results | Averaged loads and coefficients, surface pressure and wake in 3D with playback, post-processor tables plotted |
| Sweeps | Angle of attack, sideslip and speed as batched runs: lift curve, drag polar, L/D, span loading, CSV export |
| Static stability | Lift-curve slope, pitch stiffness, static margin and neutral point, weathercock stability, dihedral effect, with plain-language verdicts |
| Dynamics | Coupling to MBDyn through preCICE: a built-in rigid body on springs or your own MBDyn model; motion histories; frequency, damping ratio and a stability verdict fitted to the response |
| Guide | A full user guide with the theory, inside the program and in [docs/USER_GUIDE.md](docs/USER_GUIDE.md) |
| Updates | Checks this repository's GitHub releases and downloads the installer on request |
| Your own set-up | Nothing is fixed to one configuration: any WSL distribution, your own program names or paths, a command and environment variables for each run, your own model axes for sweeps, your own preCICE file and run script, and free "extra lines" for every DUST input file, so options without a form can still be written |

| | |
|---|---|
| ![Sweep summary with static-stability numbers](docs/img/sweep-summary.png) | ![Dynamics and stability of a coupled run](docs/img/dynamics.png) |
| ![Structure and coupling page](docs/img/coupling.png) | ![Light theme](docs/img/light.png) |

## Install

Download `Dustbench-<version>-setup.exe` from the releases page and run it. It installs for the current user without administrator rights and can start the dependency set-up afterwards.

Without the setup file, unpack `Dustbench-<version>-windows.zip` and double-click `Install.cmd`, or just run `dustbench.exe` from anywhere: it is a single file.

### DUST, and what coupled runs need

DUST is a Linux program; on Windows it runs inside WSL. The set-up script (`setup\install-deps.ps1`, also reachable from the Project page) installs WSL with Ubuntu 22.04 and builds DUST from source. It explains each step and asks before every download.

Runs coupled to MBDyn additionally need DUST built with `-DWITH_PRECICE=ON` (the ready-made DUST packages do not include the coupling), preCICE 2 with `pyprecice`, and MBDyn's `develop` branch configured with `--enable-python`. The script has an optional stage for these.

### Demo mode

"Demo" on the Project page replaces DUST with a stand-in that writes made-up numbers in DUST's file layout. It exists so the program can be tried, and a case's set-up checked, with nothing installed. Demo numbers are not aerodynamic results; every screen that shows them says so.

## Status: what has and has not been tested

Tested on the development PC, which has neither WSL nor DUST:

- The unit tests (`.\dev.ps1 test`): input-file writers and round trips, the mesher, result reading, load summation, the sweep derivatives, the frequency-and-damping fit, the rigid-body dynamics, the generated coupling files, the update check's parsing.
- Every page of the GUI with the demo solver, by looking at pictures the program takes of itself (`--shot`).

Not tested, because it needs software that PC does not have:

- Any run of real DUST, through WSL or natively, and therefore reading result files written by DUST itself rather than by the demo.
- Any coupled run. The preCICE configuration, the MBDyn model and the run script follow DUST's own coupled examples and manual, but have never been executed against preCICE and MBDyn.
- The dependency set-up scripts and the Inno Setup installer.
- The release workflow.

Treat a first real run as a test of the tool as much as of your case, and please report what breaks.

Known limits: sums of moments omit lifting-line section moments; rotor blade previews are approximate and hinges are not shown; visualisation (VTK) output is for ParaView, not shown in the program; blocks without a form (hinges, for example) are carried through as extra lines, unchecked and not drawn.

## Build from source

Requires Rust (stable). The repository pins the `x86_64-pc-windows-gnullvm` toolchain so it builds without Visual Studio:

```powershell
.\dev.ps1 test
.\dev.ps1 run
.\dev.ps1 package
```

That toolchain ships only a few Windows import libraries. `winlibs\make-importlib.ps1` generates the missing ones from the DLLs in `System32`; run it once before the first build. With Visual Studio's build tools installed you can instead build with `cargo +stable-x86_64-pc-windows-msvc build --release`.

`dev.ps1 package` writes `dist\Dustbench-<version>-windows.zip`. The setup `.exe` is built by the release workflow.

`tools\make-logo.ps1` regenerates the logo files (SVG, PNG and `.ico`).

## Releases and updates

Pushing a tag `v<version>` that matches the version in `Cargo.toml` runs `.github/workflows/release.yml`, which tests, builds, packs the installer and publishes a GitHub release. The in-app update check reads the latest release of the repository named under `repository` in `Cargo.toml`; a private repository's releases cannot be read without signing in, so updates need the repository to be public.

The user guide is also published with GitHub Pages from the `docs` folder (Settings, Pages, "Deploy from a branch", `main`, `/docs`).

## Acknowledgements

DUST is developed at Politecnico di Milano and released under the MIT licence; see its website for the manual and the papers to cite when you publish results obtained with it. MBDyn is developed at Politecnico di Milano; preCICE by the preCICE developers. Dustbench only drives these programs.

## Licence

MIT. See [LICENSE](LICENSE).
