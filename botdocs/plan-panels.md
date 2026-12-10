# Unprivileged panels

A plan: the viewer's panels -- the sidebar, the browser, the finish page's
picker and the browser's mark -- become an app like any other, using nothing
the window does for them alone. Whatever they need is a capability any app
can ask for, and if a frame has to be held, it is held by a mechanism apps
have too.

## What is privileged now

1. **Reading another layer's scene.** The browser's outline, the picker's
   hit-testing and `scene.sources` read the app's scene, which the window
   hands to the panels' thread.
2. **Editing another layer's source.** The picker's `SourceEdit` goes back
   to the window and on through `Front::rewrite`.
3. **Taking a share of the window.** The sidebar and the browser dock, and
   the canvas shrinks to what they leave.
4. **Window commands.** Zoom, scheme, mode and the layer switches come back
   as `Asked::commands`.
5. **Taking input.** Picking mode takes the canvas's clicks.
6. **Holding a frame.** The edit hold and the panels' hold in `Host::hold`,
   and the first frame's wait.
7. **A host of their own.** `window/panels.rs` is a thread of its own kind,
   not a `Front`.

## Steps

Each stands alone and removes one special case.

1. **Anchored layers.** Done. A layer is placed by an `Anchor`: in the
   window by its own fit, or over the canvas in the viewed scene's units.
   The mark is a document of its own (`mark.fui`) anchored to the canvas,
   so it pans and zooms in the frame the scene does, and the panels' thread
   is told only the zoom, as `Msg::Zoomed`, not where the scene is drawn.
   A pan still reaches the panels' thread, because it is a field of the
   `Inspector` that `Drawn` carries whole, though since step 2 nothing
   waits for it; step 4 decides what of the window's state a panel is
   given.
2. **Layers report their size; the window lays them out.** Done. A panel
   publishes a `Dock` with each scene (`layout.rs`): its edge, its scale,
   the width it was laid out across, and how much of the canvas it takes.
   The window computes every fit and the canvas from those at its size that
   frame, so a resize moves the panels in the same frame, and a sash drag
   moves the panel and the canvas together a frame late, as an app's content
   is. The panels' hold is gone; only the edit hold and the first frame's
   wait remain. Two docks on one edge are not stacked yet. The inspector
   still has its own idea of the canvas (`Inspector::canvas`, from its
   `left` and its sidebar width) for sizing the window and for tests.
3. **Fences.** A message from one layer to another may carry a fence; the
   receiver's published scene says which fences it has consumed; while one
   is pending the window holds the frame, up to `PATIENCE`. The first frame
   is a fence on each layer's first scene, and the finish edit a fence on
   the app's rebuild, replacing `Front::editing` and its counters.
4. **The panels hosted by `Front`.** Done. The sidebar (with the picker),
   the browser and the mark are three `App`s, each on its own `Front`.
   What they needed became capabilities any app has: `App::message` and
   `App::outbox` carry a `Message` (`Box<dyn Any + Send>`) in and out,
   `App::anchor` says where each scene goes (the layout types moved to
   `fairlightui-host`), `Front::try_spawn` makes an app that can fail to
   open, and `Front::settle` waits for a scene built after everything sent,
   which the first frame uses. Reload on save is `next_frame` and `wake`,
   as for a document app. `window/panels.rs` is now the three apps and the
   window's side, which still carries what one app has for another: the
   viewed scene and picks in, commands and edits out, the browser's
   selection on to the mark. A command now shows a frame later than it
   did, since nothing holds a frame for the sidebar's answer, and an
   intent that only asks the window for something still rebuilds the
   sidebar's unchanged scene once.
5. **Capabilities between layers.** Watch another layer's scenes; send it
   edits or messages, straight to its build thread rather than through the
   window's; issue window commands; capture input over another layer's
   region. Decide here what an app is allowed: whether any app may edit any
   other's source.
6. **Edits made by their target.** The picker sends "set this literal to X"
   and the app turns it into a `SourceEdit` against its own `Sources`, so
   the inspector need not know byte ranges and the target checks `was`
   itself.
