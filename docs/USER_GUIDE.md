# Dustbench user guide

Dustbench is a Windows workbench for DUST, the open-source mid-fidelity aerodynamic solver from Politecnico di Milano. It builds DUST's input files from forms, runs the three DUST programs, shows the run while it happens, and turns the results into loads, coefficients, polars and stability numbers. It can also couple DUST to the multibody solver MBDyn for dynamic response.

This guide has two halves. The first explains how to use every page. The second explains the theory: what DUST computes, how Dustbench turns its output into the numbers on screen, and where those numbers stop being trustworthy.

## 1. What Dustbench does and does not do

Dustbench does not solve any aerodynamics itself. DUST does. Dustbench is the front end:

- it writes `dust_pre.in`, the geometry files, `References.in`, `dust.in` and `dust_post.in`;
- it starts `dust_pre`, `dust` and `dust_post` and reads what they print and write;
- it sums element forces from DUST's result files into loads and coefficients;
- it batches runs into sweeps and fits stability derivatives to them;
- for coupled runs it writes the preCICE configuration, an MBDyn model and a run script, and reads MBDyn's node motion.

The one exception is demo mode, described in section 2.4. Demo mode replaces DUST with a stand-in that writes made-up numbers in DUST's file layout, so the program can be tried with nothing installed. Demo numbers are not aerodynamic results and every screen that shows them says so.

## 2. Installing

### 2.1 Dustbench itself

Run the installer (`Dustbench-<version>-setup.exe`) from the project's GitHub releases page. It installs for the current user, needs no administrator rights, and adds a Start-menu entry. Dustbench is a single program file with no runtime to install.

### 2.2 DUST

DUST is a Linux program. On Windows it runs inside WSL, the Linux layer built into Windows 10 and 11. The installer offers to set this up, and the same set-up can be started later from Project, Program and updates, with the button "Set up DUST, MBDyn and preCICE in WSL…". The set-up script opens in its own window, explains each step, and asks before every download or installation. Its steps are:

- WSL with Ubuntu 22.04 (needs administrator rights and one restart of Windows);
- the compilers and libraries DUST needs, from Ubuntu's own package source;
- DUST, built from its source code.

After it finishes, choose "DUST inside WSL" on the Project page and click Test connection.

### 2.3 MBDyn and preCICE, for coupled runs

Coupled runs need more, all inside WSL:

- DUST built with the option `-DWITH_PRECICE=ON`. The ready-made DUST packages do not include the coupling, which is why the set-up builds DUST from source;
- the preCICE coupling library, version 2, and its Python package `pyprecice`;
- MBDyn from its `develop` branch, configured with `--enable-python`;
- DUST's adapter scripts `mbdynAdapter.py` and `mbdynInterface.py`, found in `utils/adapter` of the DUST source.

The set-up script has an optional stage for these. Enter the adapter folder on the Structure & coupling page under Programs inside WSL.

### 2.4 Demo mode

Choose "Demo" on the Project page to run everything with the built-in stand-in. It writes geometry, result files, loads, sweep results and (for coupled cases) a body motion, all synthetic. Use it to learn the program and to check a case's set-up before the real run. Never report demo numbers.

## 3. A first run

1. Start Dustbench. A rectangular wing is already loaded.
2. On Project, click "Save to folder…" and pick an empty folder. Choose how DUST is run.
3. Look at the wing on Geometry & mesh. Drag to turn the view, scroll to zoom.
4. Click Run All on the ribbon, or press F5. The preprocessor, solver and post-processor run one after another. The log, a progress bar, the load history and a 3D view update while the solver works.
5. On Results, read the averaged loads and coefficients, play the flow field back, and open the files the post-processor wrote.

### 3.1 The window

The ribbon across the top holds the commands, grouped on six tabs:

| Tab | What is on it |
|---|---|
| Home | new, open, save, write inputs, run all, stop, and shortcuts to the results |
| Model | the set-up pages, the input check and writing the input files |
| Analysis | each run stage on its own, the live view, and sweeps |
| Results | loads, flow, dynamics, files, and the sweep plots |
| View | light or dark colours, and the project folder |
| Learn | the guide by chapter, the online guide, updates and the DUST set-up |

The Workflow list on the left holds the same pages in the order a case is built: set-up, solve, review. The bar at the bottom shows the last message, run progress, and how DUST is being run.

Dustbench starts in a dark theme with a true-black background. View, Light or Dark switches; the choice is remembered.

| Key | Does |
|---|---|
| F5 | run all stages |
| F1 | open this guide |
| Ctrl+S | save the project |
| Ctrl+O | open a project folder |

## 4. The pages

### 4.1 Project

Name and folder of the project, templates, how DUST is run, the update check and the dependency set-up, and a list of problems the program can see in the inputs. A project is a folder: the settings are kept there in `project.dustbench.json` and DUST's files are written next to it. Changes are saved automatically a moment after you make them.

Opening a folder that holds a hand-written DUST case imports it. Keywords and whole blocks that have no form in Dustbench (hinges, for example) are kept as they are under "Extra lines" and written back unchanged; the Project page lists them. The first time Dustbench overwrites a hand-written input file it copies the original to `inputs_before_gui`.

"Own programs and environment" (shown for WSL and native runs) sets the name or full path of each of the three DUST programs, a command line run before every stage in WSL (to load modules or a Python environment), and environment variables. Leave them empty for the usual `dust_pre`, `dust` and `dust_post`.

### 4.2 Geometry & mesh

Each component is one lifting or non-lifting part. A parametric component is defined by sections (chord, twist, airfoil) and the regions between them (span, sweep, dihedral, number and spacing of elements). The element type decides the aerodynamic model:

| Type | Model | Use for |
|---|---|---|
| p | surface panels | thick bodies and wings where thickness matters |
| v | vortex lattice | thin lifting surfaces, fast |
| l | lifting line | blades and wings with airfoil tables, includes stall and profile drag |

Components can also come from mesh files (CGNS, basic, pointwise, revolution); those are shown only after `dust_pre` has run. "Symmetry" mirrors a half model. The table under the view lists element counts and the worst aspect ratio.

### 4.3 Reference frames

Every component sits in a reference frame. A frame has a parent, an origin and an orientation, and can move: a prescribed translation and rotation, or a rotor with a number of blades, an axis and a rotation rate. Tilting the frame of a wing is one way to set its angle of attack.

### 4.4 Solver settings

Time span and step, free stream, reference values, wake handling, and model options. Only values that differ from DUST's defaults are written. The panel on the right shows `dust.in` as it will be written. Section 7.6 explains how to choose the time step.

### 4.5 Structure & coupling

Couples the case to MBDyn. Tick the components the structure moves, then choose the structure:

- Rigid body on springs: Dustbench writes the MBDyn model. Give the body node, mass, centre of mass, inertia, and for each of the six directions whether it is free, with a spring, a damper and a starting value. The page shows the body's natural frequencies without air loads and warns when the time step is too coarse for them.
- My own MBDyn model: give your `.mbd` file and a file with the node positions. Each component follows the nodes either as one rigid piece or through radial-basis interpolation (`rbf`) for flexible surfaces.

The panel on the right shows every file the coupling adds. Section 7.10 explains the coupling.

Under "Own files" you can name your own preCICE configuration and your own run script. Dustbench then uses them and never writes or overwrites them; left empty, it writes `precice-config.xml` and `run_coupled.py` itself.

### 4.6 Run

"Run all", or each stage on its own, and Stop. While the solver runs you see its output, the step count with a time estimate, total force and moment against time, a convergence curve and the flow in 3D. With the coupling on, the solver stage starts DUST, MBDyn and the adapter together.

Starting the solver when results exist asks first, then deletes the old results so old and new files cannot mix.

### 4.7 Post-processing

The list of `dust_post` analyses: integral loads, visualisation files, sectional loads, probes, flow fields and others. Visualisation files are VTK, for ParaView.

### 4.8 Results

- Loads and coefficients: averages and scatter from a chosen time on, in body and wind axes, and their histories.
- Surface and wake (3D): pressure coefficient, pressure, circulation or force on the surface, with wake panels and particles, for any result or as playback.
- Dynamics & stability: for coupled cases, the motion of the structure and its frequency, damping and stability verdict.
- Post-processor files: tables written by `dust_post`, plotted.

### 4.9 Sweeps & stability

Runs the case at a series of angles of attack, sideslip angles or speeds, each as its own DUST case in a subfolder of `sweep`. The results are the lift curve, the drag polar, the moment curves, the span loading, and a summary of static stability: lift-curve slope, static margin, neutral point, weathercock stability and dihedral effect. Section 7.8 has the definitions.

"Axes of the model" tells the sweep how your model is laid out: the direction the air moves at zero angles, and which way is up. The defaults are DUST's usual x downstream and z up. A model built another way (nose along −y, or z down) needs only these two directions changed; angles, coefficients and the neutral point then follow them.

### 4.10 Guide

This document.

### 4.11 Settings the forms do not cover

The forms cover the common options, not every one DUST has. Nothing is out of reach because of that:

| Where | What you can add |
|---|---|
| Project, Preprocessor file, Extra lines | lines for `dust_pre.in` |
| Geometry & mesh, Extra lines | lines for that component's file, whole blocks such as hinges included |
| Reference frames, Extra lines | lines for that frame's entry in `References.in` |
| Solver settings, Extra lines | lines for `dust.in` |
| Post-processing, Extra lines | lines inside one analysis, or, at the bottom, for the whole file |

Lines are written exactly as typed, one `keyword = value` per line. A block is typed the way DUST reads it: `name = {`, its lines, then `}`. The preview on each page shows the file as it will be written. Dustbench does not check these lines; DUST does when it reads them.

The rest of the set-up is open in the same way: the WSL distribution, the folder, name or full path of each DUST program, a command run before each stage and environment variables (Project); the Python, MBDyn, adapter folder, preCICE file and run script of a coupled run (Structure & coupling); the reference values and moment point (Results); and the axes, ranges and fitting range of a sweep (Sweeps & stability).

### 4.12 Starting from the command line

```
dustbench <folder>                  open that project folder
dustbench --demo <folder>           make the wing template there in demo mode, and open it
dustbench --demo-coupled <folder>   the same with the pitch–heave template
dustbench --demo-rotor <folder>     the same with the hovering-rotor template
dustbench --version
   ... --then run | sweep           start a full run, or the sweep, at once
   ... --show <view>[,<view>]       open on a view: page:<name>, results:<tab>, ribbon:<tab>,
                                    study:<tab number>, guide:<heading>, new, theme:light
   ... --shot <file.png>            save a picture of the window once any run has ended, then close
```

## 5. Workflows

### 5.1 Steady loads of a wing

Start from the Rectangular wing template. Set chord, span and airfoil on Geometry & mesh, speed and density on Solver settings, and the reference area, chord and span on Results. Run all. Judge convergence on the Run page: the force has to go flat and the change between results has to fall. Read the averages from a time after the start-up transient.

### 5.2 A rotor

Start from the Hovering rotor template. Lifting-line blades need an airfoil table (`.c81`) for each section. The frame of the blades is a rotor: blade count, axis and rotation rate. Choose the time step so one step turns the rotor by 5 to 10 degrees, and run several revolutions so the wake develops.

### 5.3 Characterising a configuration

On Sweeps & stability switch on the angle-of-attack sweep, for example −4° to 10° in 8 runs. Set the end time so each run settles; the Table tab lists the scatter of CL for each run as a check. Read the lift curve, the polar and L/D. Add a sideslip sweep for the lateral derivatives.

### 5.4 Static stability and where to put the centre of mass

Set the moment point (Results, Reference values) to the centre of mass you have in mind and run an angle-of-attack sweep. The summary gives the neutral point. The aircraft is statically stable in pitch when the centre of mass is ahead of the neutral point; the distance between them in chord lengths is the static margin. The neutral point does not depend on the moment point you chose, so one sweep answers the question for every centre-of-mass position.

### 5.5 A coupled run and dynamic stability

Start from the Pitch–heave wing template: a wing held by a heave spring and a pitch spring, released from 2° of pitch. Run all. On Results, Dynamics & stability, the pitch and heave histories are plotted and each oscillation is reported with its frequency, damping ratio and time to half or double. A positive damping ratio means the motion dies out.

### 5.6 Finding a flutter speed

Flutter is the speed at which the damping of a coupled motion reaches zero. Repeat the coupled run at rising speeds, note the damping ratio of the least-damped motion each time, and find where it crosses zero. Close to that speed the motion decays or grows slowly, so run longer there.

## 6. Files in the project folder

| File | Written by | Purpose |
|---|---|---|
| project.dustbench.json | Dustbench | every setting of the project |
| dust_pre.in, geometry files, References.in, dust.in, dust_post.in | Dustbench | DUST's inputs |
| geo_input.h5 | dust_pre | the mesh |
| Output/…_res_NNNN.h5 | dust | one result per output time |
| Postpro/… | dust_post | tables and VTK files |
| precice-config.xml, run_coupled.py, refConfigNodes.in, structure/… | Dustbench | coupled runs |
| structure/Output/… | MBDyn | motion of the structure |
| sweep/… | Dustbench and DUST | one case per sweep run, and sweep_results.json |
| inputs_before_gui/… | Dustbench | hand-written inputs, copied before their first overwrite |

## 7. Theory

### 7.1 The flow model

DUST treats the air as incompressible and inviscid, with all vorticity confined to thin layers: the surfaces of bodies and the wakes they shed. Outside those layers the flow has a velocity potential φ whose Laplacian is zero. Such a flow is fixed completely by conditions on its boundaries, so only surfaces and wakes are meshed, never the volume of air. This is what makes the method fast compared with solving the full flow equations, and it is also its limit: boundary layers, separation and shocks are not in the model. DUST calls itself mid-fidelity for this reason. It can apply a compressibility correction for moderate Mach numbers; treat results above roughly Mach 0.6 with care.

The condition on a body is that air does not pass through it:

```
(u_air − u_body) · n = 0     on the surface, n the surface normal
```

`u_air` is the free stream plus the velocity induced by every surface element and every piece of wake. `u_body` is the surface's own velocity, which is how moving frames, rotors and the structure's motion enter.

### 7.2 Surface panels (type p)

A thick body is covered with quadrilateral and triangular panels carrying a constant source strength σ and a constant doublet strength μ. Following Morino's formulation, the potential inside the body is held constant. The source strengths then follow directly from the normal velocity of the body relative to the free stream, and the doublet strengths are the unknowns of a linear system with one equation per panel. The doublet strength is the jump of potential across the surface, and its gradient along the surface gives the tangential velocity.

Pressure comes from the unsteady Bernoulli equation:

```
(p − p_inf) / ρ  =  ½ U_inf²  −  ½ |u|²  −  dφ/dt
```

The last term is what makes a start-up or an oscillation different from a steady state. The force on a panel is its pressure times its area along its normal.

### 7.3 Vortex lattice (type v)

A thin lifting surface is represented by its mean surface, with a vortex ring on each element. A ring of circulation Γ is equivalent to a panel of constant doublet strength. The no-through-flow condition is applied at one point per element, giving a linear system for the Γ values. Thickness is ignored. The force on each element comes from the pressure jump across the surface, which for steady flow reduces to the Kutta–Joukowski law, force per unit length = ρ u × Γ, plus a term with dΓ/dt for unsteady flow.

### 7.4 Lifting lines (type l)

A lifting line replaces a blade or wing by a single line of vortex segments along the span. Each segment's circulation is tied to the lift of a two-dimensional airfoil at the local flow angle:

```
ρ U Γ  =  ½ ρ U² c · cl(α_local, Re, Mach)
```

`cl` is read from airfoil tables, so the method inherits stall, profile drag and pitching moment from measured or computed section data. Because `α_local` itself depends on the circulation of every segment through the induced velocity, the equations are non-linear and solved by iteration at each time step. This is the only element type whose drag includes profile drag and whose lift can stall.

### 7.5 The wake

Lift requires circulation, and circulation that changes along the span or in time must be shed into the flow. At each trailing edge the Kutta condition fixes the strength of the newly shed wake to the difference of the doublet strengths (or the circulation) of the elements meeting there. DUST carries the first few rows of wake as panels attached to the trailing edge. Further downstream each wake panel is converted into vortex particles: points carrying a vector of vorticity, with no connection to one another.

Particles move with the local velocity, and their vorticity vector α evolves by stretching and by viscous diffusion:

```
dx/dt  =  u(x)
dα/dt  =  (α · grad) u  +  ν · (diffusion between neighbouring particles)
```

Because particles are not connected, the wake can roll up, pass through a following rotor or wrap around a body without the mesh tangling that a panel wake would suffer. The cost of every particle acting on every other grows with the square of their number, so DUST can group distant particles with a fast multipole method on an octree of boxes. Particles that leave the particle box set in Solver settings are deleted.

### 7.6 Marching in time, and convergence

Each time step: move the bodies, shed a new row of wake, solve for the surface strengths, compute loads, then move the wake. Even a steady problem is solved this way, starting impulsively and running until the loads stop changing. Three rules of thumb:

- Time step. A wake element shed in one step should be about as long as a trailing-edge element is wide in the chordwise direction: `dt ≈ (chordwise element size at the trailing edge) / U`. For rotors, 5 to 10 degrees of rotation per step.
- Run length. The starting vortex must be carried far enough away not to matter: for a wing, a distance of 10 to 20 chords or several spans; for a hovering rotor, many revolutions.
- Convergence check. The Run page plots the change of the total force between results on a logarithmic scale, as a fraction of the largest force the run has reached. A settled solution shows flat forces and a change that has fallen by orders of magnitude. An oscillating but bounded load, for example from a rotor, is converged when its cycles repeat.

### 7.7 Loads and coefficients

Each result file holds a force vector for every element. Dustbench sums them:

```
F  =  sum of dF over elements
M  =  sum of (r_element − r_moment_point) × dF
```

The distributed moments DUST stores for lifting-line sections are not added, so pitching moments of lifting-line components miss the airfoil's own moment. `dust_post`'s integral loads include it; compare the two if it matters.

Axes are x downstream, y to the right wing, z up. With dynamic pressure `q = ½ ρ U²`, reference area S, chord c and span b:

| Coefficient | Definition | Positive |
|---|---|---|
| CL | lift / (q S), lift perpendicular to the free stream | up |
| CD | drag / (q S), drag along the free stream | downstream |
| CY | F_y / (q S) | to the right |
| Cm | M_y / (q S c) | nose up |
| Cl (roll) | −M_x / (q S b) | right wing down |
| Cn | −M_z / (q S b) | nose right |

In a sweep the free stream for angle of attack α and sideslip β is

```
U_inf  =  U · ( cos α cos β,  −sin β,  sin α cos β )
```

so positive α brings the flow from below and positive β from the right. Lift is measured along `(−sin α, 0, cos α)`.

These formulas are written for x downstream and z up. With other axes set on the Sweeps page, read x as your wind direction, z as your up direction and y as the direction to the right that completes them: the free stream is `U (cos α cos β · x̂ − sin β · ŷ + sin α cos β · ẑ)`, forces and moments are taken along those three directions, and the span loading is collected along ŷ. Each element's force is shared among the strips its own span covers, so the curve does not depend on how the mesh lines up with the strips.

Drag deserves a warning. Panels and vortex lattices give induced drag only, the drag due to lift. Friction and pressure drag of the boundary layer are absent. Only lifting-line components with tables include profile drag. Absolute drag and L/D from a panel model are therefore optimistic; differences between configurations are more reliable than the values.

### 7.8 Static stability

Static stability asks which way the moments push after a small disturbance.

Pitch. Over the range where lift and moment are straight lines in α:

```
CL  =  CL_alpha · (α − α_0)
Cm  =  Cm_0 + Cm_alpha · α
```

Dustbench fits both lines by least squares over the chosen α range and reports the slopes per radian with R², the quality of the fit. A nose-up disturbance raises α. The aircraft is statically stable in pitch when the moment that follows is nose-down: `Cm_alpha < 0`.

Moving the moment point aft by a distance Δx changes the moment by Δx times the lift, so

```
Cm_alpha (new point)  =  Cm_alpha + (Δx / c) · CL_alpha
```

The neutral point is the moment point at which the moment no longer changes with α:

```
x_np  =  x_moment_point  −  c · Cm_alpha / CL_alpha
static margin  =  (x_np − x_cg) / c  =  −dCm/dCL
```

A positive static margin, centre of mass ahead of the neutral point, is stable. Typical aircraft fly with 5 to 15 percent. The neutral point is a property of the shape, so it comes out the same whatever moment point the sweep used.

Stability alone is not enough to fly: the aircraft must also trim, meaning Cm = 0 at the lift it needs. With a stable slope that requires a positive moment at zero lift, `Cm_0 > 0`, which is what tailplane setting, reflex or sweep with washout provide. The summary reports Cm at zero lift for this reason.

Sideslip. From a β sweep Dustbench fits three slopes:

| Derivative | Stable sign | Meaning |
|---|---|---|
| Cn_beta | positive | weathercock stability: the nose turns into the relative wind |
| Cl_beta (roll) | negative | dihedral effect: the aircraft rolls away from the sideslip |
| CY_beta | usually negative | side force opposing the sideslip |

### 7.9 The drag polar

For the fitted α range Dustbench fits

```
CD  =  CD_0 + k · CL²          k = 1 / (π · AR · e),   AR = b² / S
```

and reports `e`, the span efficiency. An elliptic span loading gives e = 1 for a planar wing. `CD_0` from a panel or lattice model is close to zero because there is no friction drag in the model. The Span loading tab shows the lift per unit span behind these numbers.

### 7.10 Coupling with MBDyn

In a coupled run two programs advance together. MBDyn integrates the structure: bodies, joints, springs, beams. DUST computes the air loads on surfaces that follow the structure. The library preCICE passes data between them and controls the time stepping.

At a set of coupling nodes MBDyn sends position, rotation, velocity and angular velocity; DUST sends back force and moment. A component coupled as rigid follows one node as a whole:

```
x  =  x_node + R(θ) · (x_0 − x_node_0)
```

where `x_0` is the point's starting position and `R(θ)` the rotation of the node. A component coupled with `rbf` follows many nodes, its surface interpolated between them, which is how flexible wings and blades deform. The air loads of each component are reduced to forces and moments at its nodes.

Coupling is implicit: within every time step the two programs repeat the exchange until motion and loads agree to the tolerance set on the page, with Aitken under-relaxation of the loads to keep the iteration stable. This matters when the air's inertia is comparable to the structure's; an explicit hand-over once per step can then go unstable for numerical reasons alone.

The coupled programs are started by `run_coupled.py` in the case folder: DUST first, then MBDyn, then DUST's own adapter, which connects MBDyn's socket interface to preCICE. The structure starts one time step before DUST, as in DUST's own examples.

### 7.11 The built-in rigid body

The body has mass m, centre of mass at offset r from the node, and inertia J about the centre of mass. For small motions of the node, with displacement x and rotation θ, MBDyn's equations reduce to

```
M · q''  +  C · q'  +  K · q  =  Q_aero          q = (x, θ)

M  =  |  m·I          −m·[r]× |
      |  m·[r]×   J − m·[r]×[r]× |
```

K and C are diagonal: the spring and damper of each free direction. Locked directions are removed. The off-diagonal blocks of M are why a centre of mass that is not at the node couples heave and pitch, which is the mechanism of classical bending–torsion flutter. The natural frequencies shown on the page are those of this system with no air loads and no damping. MBDyn itself integrates the full non-linear equations, so large rotations are handled in the real run.

### 7.12 Frequency and damping from a time history

A linear system disturbed and left alone moves as a sum of modes, each a sine wave whose size grows or decays exponentially:

```
y(t)  =  y_0  +  sum over modes of   A · exp(σ t) · cos(ω t + phase)
```

Dustbench recovers σ and ω from the samples with linear prediction (Prony's method): for such a signal every sample is a fixed linear combination of the few before it. The coefficients are found by least squares, the roots z of the polynomial they define give `σ + iω = ln(z) / Δt`, and a second least-squares fit gives each mode's amplitude. The signal is first thinned to about 16 samples per cycle, which keeps the fit well conditioned, and the model order is raised only while it improves the fit clearly.

For each mode the page reports

```
frequency       f  =  ω / 2π
damping ratio   ζ  =  −σ / sqrt(σ² + ω²)
time to half or double  =  ln 2 / |σ|
```

and the share of the motion the fit leaves unexplained. The verdict is "stable" when every significant mode decays, "unstable" when one grows, and undecided when the growth rate is too small to tell apart from zero within the time simulated. A large unexplained share means the motion is not a clean sum of modes, typically because the flow's start-up transient is still in the window (move the "From t" value later) or the motion is large enough to be non-linear.

### 7.13 Dynamic stability and flutter

A statically stable aircraft or wing can still be dynamically unstable: the restoring moment exists, but the oscillation it causes gains energy from the air each cycle. Flutter is the classic case, where bending and torsion couple through the air loads and the mass offset. Below the flutter speed the least-damped mode has a positive damping ratio; at the flutter speed it is zero; above it the motion grows. Divergence is the static counterpart: the aerodynamic twisting moment grows faster with twist than the structure's restoring moment, and a mode appears with no oscillation and a positive growth rate.

Time-domain runs find these boundaries by repetition: one coupled run per speed, damping ratio noted each time (workflow 5.6).

### 7.14 What demo mode computes

So that it can never be mistaken for a solver, here is all of it. Surface pressure is a closed-form guess from the angle between each element and the free stream, multiplied by a start-up curve borrowed from Wagner's function. The wake is the trailing edge copied downstream at the free-stream speed. For coupled cases the body is integrated on its springs under a quasi-steady strip-theory lift with a lift-curve slope of 5 per radian. Nothing in it satisfies the flow equations.

## 8. Good practice and limits

- Refine until the answer stops changing: element counts, time step and run length all need this check.
- Keep element aspect ratios moderate and cluster elements toward leading edges, tips and trailing edges.
- Keep the particle box large enough that the wake leaving it no longer influences the loads.
- Potential flow does not separate. Results at high angles of attack are wrong unless lifting lines with tables model the stall.
- Moments summed by Dustbench omit lifting-line section moments (section 7.7).
- The mesh preview is Dustbench's own reconstruction; the mesh `dust_pre` wrote is the truth and can be shown once it exists. Rotor blade previews are approximate and hinges are not shown.
- Visualisation (VTK) files are for ParaView; Dustbench does not display them.
- Imported hand-written cases keep keywords and blocks that have no form (hinges, for example) as extra lines. They are written back unchanged but are not shown in the 3D preview, and Dustbench does not check them.
- Whatever you type under Extra lines, and your own preCICE file or run script, are yours: Dustbench passes them on without checking them.

## 9. Updates

Dustbench reads the latest release of its GitHub repository: once at start if the box on the Project page is ticked, and whenever you click "Check for updates". The check is a single request for the release information and sends nothing about you or your projects. When a newer version exists you can download its installer to your Downloads folder and start it; nothing is downloaded or installed without a click. Only files from the repository's own releases are accepted.

## 10. Troubleshooting

| Symptom | Likely cause and fix |
|---|---|
| "Could not start wsl.exe" | WSL is not installed. Use the dependency set-up, or switch to demo mode. |
| Test connection finds WSL but not DUST | DUST is not on the PATH inside WSL. Enter its folder under DUST folder. |
| The solver stops at once with an error about a file | An airfoil or table file is not in the case folder, or an output folder is missing. See Checks on the Project page. |
| Forces never settle | Time step too large, run too short, or particle box too small. |
| Forces explode after some time | Wake particles passing close to a surface. Refine the time step or enable DUST's wake–body options. |
| Coupled run: "the MBDyn adapter could not be loaded" | Adapter folder, MBDyn Python folder or pyprecice missing. See Structure & coupling. |
| Coupled run hangs at the start | One of the two programs failed to start; preCICE waits for the other. Check the log and `structure/Output/*.txt`. |
| Coupled run diverges in the first steps | Lower the first relaxation, raise the iteration limit, or reduce the time step. |
| Dynamics tab: "no node records yet" | MBDyn wrote no `.mov` file: the run did not start, or your own model switches text output off. |
| Update check: no published release found | The repository has no release yet, or it is private. |

## 11. Sources and further reading

- DUST website and user manual: https://www.dust.polimi.it
- M. Tugnoli, D. Montagnani, M. Syal, G. Droandi, A. Zanotti, "Mid-fidelity approach to aerodynamic simulations of unconventional VTOL aircraft configurations", Aerospace Science and Technology, 2021.
- A. Savino, A. Cocco, A. Zanotti, M. Tugnoli, P. Masarati, V. Muscarello, "Coupling mid-fidelity aerodynamics and multibody dynamics for the aeroelastic analysis of rotary-wing vehicles", Energies, 2021.
- J. Katz, A. Plotkin, "Low-Speed Aerodynamics", Cambridge University Press: panels, vortex lattices, unsteady wakes.
- L. Morino, C.-C. Kuo, "Subsonic potential aerodynamics for complex configurations: a general theory", AIAA Journal, 1974.
- G. S. Winckelmans, A. Leonard, "Contributions to vortex particle methods for the computation of three-dimensional incompressible unsteady flows", Journal of Computational Physics, 1993.
- MBDyn: https://www.mbdyn.org — preCICE: https://precice.org
- B. Etkin, L. D. Reid, "Dynamics of Flight: Stability and Control": static margin, stability derivatives.
- R. L. Bisplinghoff, H. Ashley, R. L. Halfman, "Aeroelasticity": flutter and divergence.
