---
title: Dustbench
---

![Dustbench logo](img/logo-256.png){: width="96" }

Dustbench is a Windows workbench for [DUST](https://www.dust.polimi.it), the open-source mid-fidelity aerodynamic solver from Politecnico di Milano.

- Build a case from forms: components, meshes, reference frames, solver settings.
- Run `dust_pre`, `dust` and `dust_post` and watch the run: log, progress, loads, convergence, the flow in 3D.
- Read loads and coefficients, play back the surface and wake, plot post-processor files.
- Sweep angle of attack, sideslip and speed for polars and static stability.
- Couple the case to MBDyn through preCICE for dynamic response, frequency, damping and stability.

- Nothing is fixed to one configuration: your own programs, paths, axes and coupling files, and free extra lines for every DUST input file.

![The Run page during a run](img/run.png)

Pictures on this site were made with the built-in demo solver; the numbers in them are synthetic.

## Read

- [User guide and theory](USER_GUIDE.html): every page, the workflows, and what the numbers mean.

## Get it

- [Latest release]({{ site.github.repository_url }}/releases/latest): the installer and a zip.
- [Source code]({{ site.github.repository_url }})

DUST itself is a Linux program and runs inside WSL; the installer can set that up. Dustbench also has a demo mode that needs nothing installed and writes clearly labelled synthetic data.
