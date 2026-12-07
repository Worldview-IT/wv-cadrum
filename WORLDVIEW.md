# wv-cadrum: WorldView's copy of cadrum

This is WorldView's copy of [cadrum](https://github.com/lzpel/cadrum) (MIT,
by lzpel), imported with its history on 5 December 2026 at the 0.9.3 release
(`eec7806`, tagged `v0.9.3` here). SpeakerForge, in
`Worldview-IT/wv-platform`, reaches OpenCASCADE (OCCT) through it, behind its
own interface crate, `packages/solid-kernel`. ADR 0008 there records why
(section 3, and the amendment of 5 December 2026).

It is a copy, not a GitHub fork. It began private and was made public on
5 December 2026, so cargo and CI fetch it without credentials and the changes
to OCCT's build are published, as the LGPL asks. Upstream is kept as the
`upstream` remote for bringing changes across.

## What differs from upstream

- **OCCT as shared libraries** (the `shared` feature). Upstream links OCCT
  statically. SpeakerForge ships OCCT as separate, replaceable DLLs beside the
  app, as the LGPL allows a user to relink them. The feature builds OCCT
  8.0.2 from source as DLLs (there are no prebuilt shared tarballs), links
  them dynamically, and gives a dependent's build script their folder as
  `DEP_CADRUM_OCCT_BIN`, through the package's `links = "cadrum_occt"`.
  The DLLs are copied into the build script's `OUT_DIR` and that folder is
  a link search path: cargo puts a search path on `PATH` for `cargo run` and
  `cargo test` only when it is inside the profile's output folder
  (`target/release`), which the OCCT build folder is not. So this crate's
  tests, and every crate that depends on it, load them without help.
- **The shared build keeps every library in `lib/`.** Upstream deletes those it
  does not link. A library beside this one may need them: Netgen, which
  SpeakerForge meshes cabinets with, links several more. Off Windows the
  deletion also took the files a program loads (`libTKernel.so.8.0`). The
  build has a revision of its own (`SHARED_REVISION`), so an older build in
  `OCCT_ROOT` is not taken for it. Off Windows the libraries are now copied
  from `lib/`, where they are, so tests load them there too.
  `DEP_CADRUM_OCCT_INCLUDE` and `DEP_CADRUM_OCCT_LIB` give a dependent's
  build script the headers and the libraries to link.
- **No code page for MSVC's resource compiler.** Upstream passes windres'
  `-C 1252` to every target. Only the shared build compiles OCCT's version
  resources, and under Ninja the flag reaches MSVC's preprocessor as a file
  name, so it now goes to non-MSVC targets only.

- **Faces named in STEP** (`Solid::write_step_named`). The writer takes a
  name for each face, by its `id`, and writes it as the face's
  `ADVANCED_FACE` name: the representation item's own, which OCCT's reader
  takes back with `read.stepcaf.subshapes.name`. SpeakerForge names a
  cabinet's faces by what made them (`front`, `cavity back`, `driver 1`), so
  its STEP export says the same. It is upstream's colour writer with one more
  pass over the faces, without XCAF, so TKXCAF stays out of the link. Plain
  `write_step` passes no names and writes what it did.
- **Faces' names read from STEP** (`Solid::read_step_named`). The reader's
  counterpart: each face's `ADVANCED_FACE` name, by the face's `id` (empty
  names and `NONE`, which writers give a face with none, are left out),
  with what the reader had to do to make solids (`StepHealing`: the loose
  faces it sewed, the solids it made of them). Names follow their faces
  through the sewing as colours do. `Solid::is_valid` asks OCCT's checker
  (`BRepCheck_Analyzer`) whether a solid is sound. SpeakerForge's STEP
  import reports both.

- **A STEP file healed** (`Solid::read_step_healed`). Upstream sews loose
  faces only where they meet exactly. This sews them across gaps up to a
  tolerance, trying wider a step at a time and keeping the tightest that
  leaves the fewest edges open, and runs `ShapeFix_Shape` on what the checker
  then refuses. `StepHealing` counts the gaps joined and the edges left open.
  `read_step` and `read_step_named` read as before.

## Building

The `shared` feature needs CMake and a C++ compiler; on Windows, run cargo
inside the MSVC developer environment (`vcvars64.bat`), with
`CMAKE_GENERATOR=Ninja` for a parallel build. Visual Studio's build tools
carry both CMake and Ninja. The first build takes OCCT's full compile; it is
kept in `target/occt-8_0_2_rev0_shared1-<target>/`, or in `OCCT_ROOT` when that
is set, which lets several checkouts share one build.

## What the LGPL asks of whoever ships the DLLs

This is a reading of the licence, not legal advice.

- Ship the DLLs as separate files, with `LICENSE_LGPL_21.txt` and
  `OCCT_LGPL_EXCEPTION.txt` from the OCCT build folder, and a notice in the
  app.
- Publish the source of the changes made to OCCT. The build keeps every file
  it changed under `OCCT-8_0_2/` in the OCCT build folder (and nothing else of
  the source tree); they come from `patches/` and from `build.rs`'s
  `patch_or_none`.
