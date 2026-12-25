# Unprivileged panels

A plan: the viewer's panels -- the sidebar, the browser, the element page's
picker and the browser's mark -- become an app like any other, using nothing
the window does for them alone. Whatever they need is a capability any app
can ask for, and if a frame has to be held, it is held by a mechanism apps
have too.

## What is privileged now

1. **Reading another layer's scene.** The browser's outline, the picker's
   hit-testing and `scene.sources` read the app's scene, which the window
   hands to the panels' thread.
2. **Editing another layer's source.** The picker's `SourceEdit` goes back
   to the window and on through `Front::rewrite` (now `Rewriter::revise`).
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
3. **Fences.** Done, after step 4. `Front::fence` marks a point in what
   has been sent to an app and `Front::reached` says whether the scene
   taken shows it; the build thread wakes the host when an awaited fence
   is reached, including when the app heard everything and built nothing.
   The window keeps a fence per scene it waits on and holds the frame
   until all are reached or `PATIENCE` passes. The finish edit fences the
   viewed app (replacing `Front::editing` and its counters) and a sidebar
   command fences the sidebar, which won back the frame step 4 cost a tab
   click. `Front::settle` is a wait on a fence. On the way, an input event
   became one message rather than up to three, so the build thread never
   builds from half of one, and the starting scheme stopped counting as a
   message, which had put the count of messages heard one ahead of the
   count sent.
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
   selection on to the mark. An intent that only asks the window for
   something still rebuilds the sidebar's unchanged scene once.
5. **Capabilities between layers.** Done, as capabilities: a host grants
   them when it makes an app, and an app holds no other way to reach
   another. `Front::link` gives a `Link`, the right to send messages
   straight to an app's build thread; `Front::rewriter` a `Rewriter`, only
   the right to edit its source; `Front::watch` grants a link's holder
   every scene an app builds, as `Watched`. `Link::ask` and every edit ask
   the receiver's host to hold the frame until answered (`Front::asked`).
   The viewer grants the sidebar and the browser the viewed app's scenes,
   the sidebar a `Rewriter` for it, and the browser a `Link` to the mark,
   so the window no longer carries scenes, edits or the selection. What is
   left on the window's side is what is the window's: the inspector, the
   zoom and the UI scale told to the panels, picks routed to whichever is
   picking, and the sidebar's commands for the inspector. Taking input
   over another layer's region (picking) is still the window's decision,
   from what the browser and the inspector say, not a capability.
6. **Edits made by their target.** The picker sends "set this literal to X"
   and the app turns it into a `SourceEdit` against its own `Sources`, so
   the inspector need not know byte ranges and the target checks `was`
   itself.

## After the plan

7. **A list of layers, not three named panels.** Done. The window keeps the
   apps over the viewed one in `Layers`, bottom first, each a
   `Front` and whether it takes the pointer. It places, draws, fences and
   routes them without knowing which is which: a pointer event goes to the
   layer holding a grab, else the topmost layer with a control under it,
   else the canvas, else the layer whose strip of the window -- what it
   takes from the canvas against its edge -- holds it, else nobody. The
   mark takes no input, so a click goes through it. `route::Target` is
   `Scene` or `Layer(i)`. Which layer is the sidebar, the browser or the
   mark is known only to `Panels`, which is now the viewer's configuration:
   it makes the three apps, grants their capabilities, and tells them what
   is the window's.
8. **Taking input over another layer as a capability.** Done.
   `Front::capture(link)` grants a link's holder the right to take the
   clicks on that app's scene, as a `Capture` it turns on and off itself.
   While any holder is taking them, the window gives a left press on that
   scene to `Front::click`, which sends each taker a `Clicked` with where
   it fell in the scene's own units, by `Link::ask`, so the frame holds for
   the answer; the scene's router never sees it, and the cursor is a
   crosshair. It applies to any layer, not only the viewed one. The viewer
   grants a capture over the viewed app to the sidebar, which takes clicks
   while the element page is open, and to the browser, which takes them
   while picking; `Panels::pick`, `Panels::picking`, the `Pick` messages
   and the window's `scene_fit` are gone. A capture is granted by message
   once its holder runs, since it is granted for the holder's link.
9. **Window commands as a capability.** Not done, and not worth doing
   yet. The outbox already is the general way an app asks its host for
   something, and only the viewer's configuration, `Panels`, knows the
   sidebar's are `Command`s, which is where that knowledge belongs. What is
   left is narrowing what the sidebar is told of the inspector -- all of it,
   pan included -- which costs a message a pan frame and builds nothing,
   since `Sidebar::stale` sees nothing it shows changed.
10. **`App::apply` saying whether anything shown changed.** Not done, and
    no longer wanted: an app of several views returns the `Arc` it kept
    from `App::view_scene` when a view has not changed, which is not
    published again (item 11), so the overlay no longer publishes a copy
    of a scene it had.
11. **One overlay app, drawn as three views.** Done. Three apps for one
    overlay cost more than they bought: what one showed of another went by
    message (the browser's selection to the mark by `Link::ask`, whether
    the browser is open to the window), two captures of the viewed scene's
    clicks were each on whenever their holder picked, and the frame hold
    had to line up answers from several apps. Their asynchrony bought only
    that the browser's outline did not slow the sidebar, unmeasured and
    curable by caching. What does matter -- the overlay never waiting on
    the viewed app, and the viewed app built as it would be alone -- is
    between the overlay and the viewed app, which stay apart.

    So the host learned that one app can draw several **views**
    (`App::views`, `App::view_scene`, `view_apply`, `view_pointer`,
    `view_focus`, `view_anchor`, all defaulting to the one view an app
    has): each a scene of its own with its own anchor and router, all built
    on the app's one thread from its one state.
    `Front::try_spawn_views` makes a front for each, which share the
    thread, the channel and the slot; a host places, routes to and draws
    them as fronts of separate apps, so `Layers`, the hold and the window
    did not change. The views built in one turn are published under one
    lock, and `Front::reached` holds out while another view of the app has
    a scene untaken, so a turn's scenes are drawn in one frame. Every view
    is asked whenever anything of the app's own might have changed it --
    an intent in any view, a message, the scheme -- and one that returns
    the `Arc` it returned last is not published. With several views the
    build thread builds while any view's slot is free, replacing an untaken
    scene with a newer: `Front::settle` settles the fronts one at a time,
    and the first waited for a build the untaken others blocked.

    `window/panels.rs` is now one `Overlay` app with views for the mark,
    the sidebar and the browser, in that order. The viewer grants it the
    viewed app's scenes, a capture of its clicks, and a `Rewriter`.
12. **One selection.** Done. The browser's selection is the overlay's: a
    click on the scene, taken while the element page or the browser is
    picking, selects in the browser and picks for the element page; a line
    chosen in the tree is the element page's pick, by the key of its
    element's own box (`Picker::choose`); and the mark outlines it while
    either is open. A click on nothing lets both go. An element whose own
    box has no finish -- a `row` -- is picked as nothing given a finish,
    as a click on one always was.

13. **Drafted edits.** Done. The element page's edits are drafts: a
    `Revision` (`fairlightui_core::source`) is an edit, the end of a step,
    an abandoned step, undo, redo, revert or commit, sent by
    `Rewriter::revise` to `App::revise`. `Hosted` reads its document
    through a `DraftFs` (`fairlightui-vio`) over its filesystem and keeps
    the steps in `fairlightui_lang::history`; a scene's `Sources::drafted`
    says where they stand. A finish slider's `Begin` and `End` close a step
    and its `Cancel` abandons one, so a drag is one step, and its edits of
    one literal fold into one. A drafted file saved elsewhere drops the
    drafts and the steps, with a notice. The history is the app's, not the
    overlay's, so it and the drafts cannot disagree.

Step 6 is open, and modest: the element page reads where each literal was
written from `Scene::sources` to show it anyway, so the gain is the target
checking its own byte ranges rather than trusting the editor's.

Since item 8: the two captures became one, the overlay's (item 11).

Since: the layer list, the routing rule and `Drawing` moved from the viewer
to `fairlightui_host::layers`, and the frame hold to
`fairlightui_host::hold` (`Hold<K>`, fences keyed by which scene each is in
what was sent to, and `PATIENCE`), with the viewer as their one user. The
plugin and Android hosts host one app each with a private `Front`, so
nothing there can be granted a capability and no fence can arise; they
should take up `Layers` and `Hold` together, when one of them hosts a
second app.
