# fairlightui — Bibliography

Reading on UI framework design: rendering, layout, reactivity, performance,
interaction models and accessibility, assembled as background for
[fairlightui-design.md](fairlightui-design.md).

The papers themselves were never committed; the citations and identifiers
here are enough to refetch any of them. **[design]** marks an entry that
informed a decision recorded in the design document, and **[report]** one read
against the code in a report.

**Contents**

- [GPU rendering / rasterization](#gpu-rendering--rasterization)
- [Text rendering](#text-rendering)
- [Layout: incrementality, parallelism, constraints, verification](#layout-incrementality-parallelism-constraints-verification)
- [Reactive / declarative architecture](#reactive--declarative-architecture)
- [Toolkit / framework architecture](#toolkit--framework-architecture)
- [Browser engines](#browser-engines)
- [Performance, energy, latency](#performance-energy-latency)
- [Accessibility](#accessibility)
- [GUI semantics / automation / testing](#gui-semantics--automation--testing)
- [Provenance and direct manipulation](#provenance-and-direct-manipulation)
- [Known gaps](#known-gaps)

---

## GPU rendering / rasterization

| Citation | Notes |
|---|---|
| Loop & Blinn, *Resolution Independent Curve Rendering using Programmable Graphics Hardware*, SIGGRAPH 2005 | Foundational implicitized-Bézier fragment-shader technique. Slug's direct ancestor. |
| Kilgard & Bolz, *GPU-accelerated Path Rendering*, ACM TOG 31(6), 2012 | "Stencil, then Cover" — the `NV_path_rendering` model. |
| Ganacim, Lima, de Figueiredo & Nehab, *Massively-Parallel Vector Graphics*, SIGGRAPH Asia 2014 | Shortcut-tree acceleration structure with parallel construction. |
| Li, Hou & Zhou, *Efficient GPU Path Rendering Using Scanline Rasterization*, SIGGRAPH Asia 2016 | Work-efficient scanline rasterization on GPU. |
| Levien & Uguray, *GPU-friendly Stroke Expansion*, arXiv:2405.00127 | The Vello/piet-gpu stroking algorithm; Euler-spiral parallel curves, output as line or arc segments for a nonzero-winding fill. Its parallel form solves expansion, which at our scale is free, and a banded distance stroke never needs a stroke-to-fill conversion. **[report — not adopted; [report-gpu-stroking.md](report-gpu-stroking.md)]** |
| Kilgard, *Polar Stroking: New Theory and Methods for Stroking Paths*, arXiv:2007.00308 | Stroke as a quad tessellation with a non-recursive facet-angle bound. The quads bow-tie, and the paper's remedy needs geometry shaders, which WebGPU lacks. **[report — not adopted; [report-gpu-stroking.md](report-gpu-stroking.md)]** |
| Wörister, Steinlechner, Maierhofer & Tobler, *Lazy Incremental Computation for Efficient Scene Graph Rendering* (draft), VRVis Research Center, Vienna, 2013 | Dependency graph synthesized from a scene graph enables in-place incremental render-cache updates. Documents that WPF and Open Inventor must rebuild a whole cache on any change. Validates the display list as the cache unit; per-subtree caches are a later optimisation. **[design — deferred]** |

## Text rendering

| Citation | Notes |
|---|---|
| Lengyel, *GPU-Centered Font Rendering Directly from Glyph Outlines*, JCGT 6(2), 31–47, 2017 — <http://jcgt.org/published/0006/02/02/> (CC BY-ND 3.0) | The Slug algorithm. Atlas-free, resolution-independent antialiased glyph rendering from Bézier outlines. Adopted for text, and its winding test reused for filled paths, where the eight-class table collapses to a straddle test and what survives is the fractional coverage. **[design — adopted]** |
| Lengyel, I3D 2018 presentation slides for the above | |
| Lengyel, *GPU Font Rendering: Current State of the Art* — <https://terathon.com/font_rendering_sota_lengyel.pdf> | Survey; useful comparison of atlas / SDF / MSDF / direct-outline approaches. |

Related, non-paper: [Slug patent US 10,373,352 dedicated to the public domain,
effective 2026-03-17](https://terathon.com/blog/decade-slug.html) ·
[MIT reference shaders](https://github.com/mightycow/Sluggish) ·
[`sluggrs` Rust/WGSL port](https://github.com/folknor/sluggrs) ·
[Slughorn, MIT C++ port](https://alphapixeldev.com/slughorn-mit-licensed-gpu-agnostic-slug-font-glyph-rendering-library-for-opengl-osg-vulkan-and-all-gpu-driven-graphics-apis/)

## Layout: incrementality, parallelism, constraints, verification

| Citation | Notes |
|---|---|
| Kirisame, Wang & Panchekha, *Spineless Traversal for Layout Invalidation*, PACMPL 9(PLDI), Article 219, June 2025 — doi:10.1145/3729322, arXiv:2411.10659 | Dirty-node priority queue with order maintenance, avoiding the auxiliary-node traversal of Double Dirty Bit. Source of the Chrome/YouTube measurement behind rebuild-per-frame, and the technique to reach for if that is ever wrong. **[design]** |
| Badros, Borning & Stuckey, *The Cassowary Linear Arithmetic Constraint Solving Algorithm*, ACM TOCHI 8(4), 2001 | Incremental dual-simplex; basis of Auto Layout. **[design — considered, rejected]** |
| Meyerovich & Bodik, *Fast and Parallel Webpage Layout*, WWW 2010 | CSS as attribute grammar; up to 80× on 16 threads. Cited in the parallelism outlook, which judges parallel layout the wrong next lever. **[design]** |
| Meyerovich, Torok, Atkinson & Bodik, *Parallel Schedule Synthesis for Attribute Grammars*, PPoPP 2013 | Synthesizes the traversal schedule; targets GPU and multicore. |
| Meyerovich, Mytkowicz & Schulte, *Data Parallel Programming for Irregular Tree Computations*, HotPar 2011 | |
| Meyerovich et al., *Superconductor: A Language for Big Data Visualization*, LASH-C 2013 | Layout **and** render both on GPU, no round-trip. |
| *Sound, Fine-Grained Traversal Fusion for Heterogeneous Trees*, arXiv:1904.07061 | |
| Panchekha & Torlak, *Automated Reasoning for Web Page Layout*, OOPSLA 2016 | First mechanized formalization of a substantial CSS fragment. |
| Panchekha et al., *Verifying Web Page Layouts* (VizAssert) | Verification of visual properties in Visual Logic. |
| *Modular Verification of Web Page Layout*, OOPSLA 2019 | |
| *GRIDS: Interactive Layout Design with Integer Programming*, arXiv:2001.02921 | |
| *A Model-based Approach to Assess Regular, Constant, and Progressive UI Adaptivity*, arXiv:2412.12389 | |
| *Enhanced Web UI Design Via Cross-Device Responsiveness Assessment*, arXiv:2512.15775 | |
| *A Pairwise Dataset for GUI Conversion and Retrieval between Android Phones and Tablets*, arXiv:2307.13225 | |

## Reactive / declarative architecture

| Citation | Notes |
|---|---|
| Czaplicki & Chong, *Asynchronous Functional Reactive Programming for GUIs*, PLDI 2013 | The Elm paper. Discrete signals, skip-recomputation, async cut-points, purely functional composable layout. **[design — pure view and rectangular composition adopted, FRP graph rejected]** |
| Graulund, Szamozvancev & Krishnaswami, *Adjoint Reactive GUI Programming*, FoSSaCS 2021, arXiv:2010.12338 | Linear/Cartesian adjoint decomposition for push-based FRP. |
| Meyerovich et al., *Flapjax: A Programming Language for Ajax Applications*, OOPSLA 2009 | |
| *Smoothly Navigating between Functional Reactive Programming and Actors*, arXiv:2008.12592 | |
| *Signal-First Architectures: Rethinking Front-End Reactivity*, arXiv:2506.13815 | Periodizes callbacks → VDOM diffing → signals, with cross-framework latency numbers. **[design — considered, rejected at our scale]** |
| Bai, *Million.js: A Fast Compiler-Augmented Virtual DOM*, arXiv:2202.08409 | Constant-time list updates by bypassing the diff. |

## Toolkit / framework architecture

| Citation | Notes |
|---|---|
| Blouin & Jézéquel, *Interacto: A Modern User Interaction Processing Model*, arXiv:2105.13428 | User interactions reified as first-class FSM objects, separate from undoable commands, joined by bindings. Evaluated on LaTeXDraw and a 44-student controlled experiment. **[design — adopted: the router's `Drag`, `Click` and `Scroll`]** |
| *Functional Shell and Reusable Components for Easy GUIs*, arXiv:2308.16024 | Argues OO toolkits tangle state management with rendering. |
| *A Unified, Cross-Platform Framework for Automatic GUI and Plugin Generation*, arXiv:2602.16047 | |
| *Bridging Design and Development with Automated Declarative UI Code Generation*, arXiv:2409.11667 | |

## Browser engines

| Citation | Notes |
|---|---|
| Anderson et al., *Experience Report: Developing the Servo Web Browser Engine using Rust*, arXiv:1505.07383 | |
| Zambre et al., *Parallel Performance-Energy Predictive Modeling of Browsers: Case Study of Servo*, arXiv:2002.03850 | Why parallel layout wins on some pages and loses on others. |
| Meyerovich, *Rethinking Browser Performance*, USENIX ;login:, 2009 | |
| *Advancing Web Browser Forensics*, arXiv:2410.12605 | Collected for its rendering-engine architecture survey. |
| *JSRehab: Weaning Common Web Interface Components from JavaScript Addiction*, arXiv:2203.06955 | |
| *Anatomizing Deep Learning Inference in Web Browsers*, arXiv:2402.05981 | |
| *WebLLM: A High-Performance In-Browser LLM Inference Engine*, arXiv:2412.15803 | |

## Performance, energy, latency

| Citation | Notes |
|---|---|
| *Energy-aware Web Browsing on Heterogeneous Mobile Platforms*, arXiv:1710.03559 | |
| *Using Machine Learning to Optimize Web Interactions on Heterogeneous Mobile Multi-cores*, arXiv:1906.08689 | |
| *Measuring and simulating latency in interactive remote rendering systems*, arXiv:1905.05411 | Automated Frame Counting; frame rate vs. latency effect sizes. |

## Accessibility

| Citation | Notes |
|---|---|
| Qiu, Sun, Xia, Zheng & Peng, *CI4A: Semantic Component Interfaces for Agents Empowering Web Automation*, arXiv:2601.14790 | Critiques raw a11y/DOM trees; instruments a component library with declared semantic tool primitives instead. Implemented across 23 Ant Design component categories. **[design — adopted as the `Semantics` plane; no AccessKit backend yet]** |
| Zhang et al. (Apple), *Screen Recognition: Creating Accessibility Metadata for Mobile Applications from Pixels*, arXiv:2101.04893 | The inverse case: what it costs when a framework declares nothing. **[design]** |
| *Screen2AX: Vision-Based Approach for Automatic macOS Accessibility Generation*, arXiv:2507.16704 | |
| *LUMOS: A Semantic Operating-System Layer for Accessibility-Grounded AI Agents*, arXiv:2606.30697 | Treats the a11y tree as a second interface plane. |
| *FixAlly: Automated Code Fix Suggestions for Accessibility Issues in Mobile Apps*, arXiv:2408.03827 | |
| *Iris: Automated and Context-Aware Repair of Color-Related Accessibility Issues*, arXiv:2308.09029 | |
| *A11YRepair: Knowledge-Enhanced Divide-and-Conquer Repair*, arXiv:2606.21926 | |
| *AccessGuru: LLMs to Detect and Correct Web Accessibility Violations in HTML*, arXiv:2507.19549 | |
| *Towards Automated Accessibility Report Generation for Mobile Apps*, arXiv:2310.00091 | |
| *Early Accessibility: Automating Alt-Text Generation for UI Icons During App Development*, arXiv:2504.13069 | |
| *Practitioner Views on Mobile App Accessibility: Practices and Challenges*, arXiv:2601.14131 | |
| *Towards Scalable Web Accessibility Audit with MLLMs as Copilots*, arXiv:2511.03471 | |
| *WebAccessVL: Violation-Aware VLM for Web Accessibility*, arXiv:2602.03850 | |
| *GenA11y: Enhancing Web Accessibility — Automated Detection of Issues with Generative AI*, FSE 2025 | |
| *LLMs for Web Accessibility: A Systematic Literature Review*, arXiv:2605.13873 | |
| *Colour Contrast on the Web: WCAG 2.1 AA Audit of Common Crawl's Top 500 Domains*, arXiv:2602.24067 | |
| *Perceptually-Minimal Color Optimization for Web Accessibility*, arXiv:2512.05067 | |
| *Self-healing test automation via accessibility tree extraction*, arXiv:2603.20358 | |

## GUI semantics / automation / testing

| Citation | Notes |
|---|---|
| *OSWorld: Benchmarking Multimodal Agents in Real Computer Environments*, arXiv:2404.07972 | Good survey of platform a11y APIs (UIA, NSAccessibility, AT-SPI). |
| *GUIrilla: A Scalable Framework for Automated Desktop UI Exploration*, arXiv:2510.16051 | Rates a11y-tree quality per element. |
| *Large Language Model-Brained GUI Agents: A Survey*, arXiv:2411.18279 | |
| *A Multimodal GUI Architecture for Interfacing with LLM-Based Conversational Assistants*, arXiv:2510.06223 | |
| *MUD: Towards a Large-Scale and Noise-Filtered UI Dataset for Modern Style UI Modeling*, arXiv:2405.07090 | |
| *Understanding Automated Web GUI Testing: Exploration Strategies and State Abstractions*, arXiv:2606.16650 | |

---

## Provenance and direct manipulation

Read for [plan-derivations.md](plan-derivations.md). Cited from memory when
the plan was written; to be checked against the papers when fetched.

| Citation | Notes |
|---|---|
| Chugh, Hempel, Spradlin, Albers, *Programmatic and Direct Manipulation, Together at Last*, PLDI 2016 | Sketch-n-Sketch: numbers carry traces of literals and operations; a drag solves the trace for one literal. The nearest prior art. |
| Mayer, Kunčak, Chugh, *Bidirectional Evaluation with Direct Manipulation*, OOPSLA 2018 | Output edits pushed back through the whole evaluator. |
| Perera, Acar, Cheney, Levy, *Functional Programs that Explain Their Work*, ICFP 2012 | Traces, backward and forward slicing as a Galois connection; trace validity, which the plan's law 4 assumes. |
| Ricciotti, Stolarek, Perera, Cheney, *Imperative Functional Programs that Explain their Work*, ICFP 2017 | The same with effects. |
| Perera et al., *Linked Visualisations via Galois Dependencies*, POPL 2022 | Fluid: a chart's parts linked to the data they came from. |
| Buneman, Khanna, Tan, *Why and Where: A Characterization of Data Provenance*, ICDT 2001 | Where-provenance, which `Lit` is. |
| Green, Karvounarakis, Tannen, *Provenance Semirings*, PODS 2007 | How-provenance, which a derivation is. |
| Abadi, Banerjee, Heintze, Riecke, *A Core Calculus of Dependency*, POPL 1999 | Dependency as noninterference: the plan's completeness law. |
| Cheney, Ahmed, Acar, *Provenance as Dependency Analysis*, DBPL 2007 | Ties provenance to dependency analysis. |
| Weiser, *Program Slicing*, ICSE 1981 | Slicing, of which a derivation's leaves are a dynamic case. |
| Foster, Greenwald, Moore, Pierce, Schmitt, *Combinators for Bidirectional Tree Transformations*, POPL 2005, TOPLAS 2007 | Lenses: GetPut and PutGet, the laws of solving for a literal. |
| Runciman, Naylor, Lindblad, *SmallCheck and Lazy SmallCheck*, Haskell Symposium 2008 | Every input to a bound: the plan's exhaustive tests. |

---

## Known gaps

Searched for, no good peer-reviewed source found. Recorded so the search
isn't repeated.

- **Immediate-mode vs. retained-mode GUI.** No peer-reviewed treatment. The
  substantive material is Muratori's 2002 talk, vendor docs (Win32,
  Direct2D), and Raph Levien's blog series (Xilem; "Towards a unified theory
  of reactive UI"; "Towards principled reactive UI").
- **Vello / piet-gpu / Forma / WebRender architecture.** Only the stroke
  expansion paper is published; the rest lives in `linebender/vello/doc/` and
  blog posts.
- **Incremental constraint solving benchmarked against incremental flexbox
  invalidation.** The two traditions do not cite each other. Genuinely open
  ground, and directly relevant if fairlightui ever needs incremental layout.
- **Jetpack Compose / SwiftUI recomposition performance.** Only theses and
  low-tier journals.
- **Cross-platform framework energy consumption.** Best sources paywalled:
  Blokland (TU Delft 2019), *An Empirical Evaluation of the UI Energy
  Consumption of React Native and Flutter*
  (<https://resolver.tudelft.nl/uuid:8708c82f-1100-4607-ba28-eaebae8b03ce>,
  artifact at Zenodo record 3260257); *Analyzing the Resource Usage Overhead
  of Mobile App Development Frameworks*, EASE 2023 (ACM DL).
- **Perez & Nilsson, *Bridging the GUI Gap with Reactive Values and
  Relations*.** Nottingham repository copy 404s; ACM DL otherwise.
