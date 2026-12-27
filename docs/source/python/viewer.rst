.. meta::
   :description: Use native and notebook viewers, update scenes, control interaction, and play or export molecular animations.

Interactive Viewers and Animation
=================================

Runtime Selection
-----------------

``Viewer.show()`` selects its backend from the Python runtime:

* Jupyter and Google Colab use an inline WebAssembly canvas.
* Plain Python scripts and terminal IPython use a native GUI window.

.. code-block:: python

   from cosmol_viewer import Viewer

   print(Viewer.get_environment())
   viewer = Viewer.show(scene, width=800, height=500)

The returned viewer must remain referenced while it is being updated.

Interactive Quality
-------------------

Use the same settings for a native window or a Notebook canvas:

.. code-block:: python

   from cosmol_viewer import RenderOptions, Viewer

   viewer = Viewer.show(scene, width=800, height=500)
   viewer.set_render_options(RenderOptions(
       render_scale=2.0,
       post_antialiasing="smaa",
   ))
   viewer.set_render_options(RenderOptions())  # Restore previous defaults.

The independent controls default to ``render_scale=1.0`` and
``post_antialiasing="none"``. Scale accepts finite numbers from 1 to 4; SMAA is
selected with ``"smaa"``. Each call replaces both settings, which survive scene
updates and animation playback.

Scaling renders scene color, depth and outlines at DPR times the chosen scale,
then downsamples on the GPU. SMAA runs at the final canvas resolution. Outline
widths, interface overlays and screenshot dimensions stay the same. A 2x scale
uses four times as many scene pixels. Targets must fit GPU limits and a
32-megapixel budget. Scene image export continues to use ``ImageOptions``.

Rust embeddings use the shared ``RenderOptions`` and ``PostAntialiasing`` types
through ``App::set_render_options``; native viewer handles provide the same
setter. For example:

.. code-block:: rust

   app.set_render_options(cosmol_viewer::RenderOptions {
       render_scale: 2.0,
       post_antialiasing: cosmol_viewer::PostAntialiasing::Smaa,
   })?;

Interaction Controls
--------------------

Viewport Diagnostics
~~~~~~~~~~~~~~~~~~~~

.. code-block:: python

   viewer.show_fps(True)
   viewer.show_camera_parameters(True)
   viewer.camera_parameter_logging(False)

The overlays appear in the upper-left corner without intercepting dragging or
zooming. They are initially hidden and independent of terminal/browser-console
camera logging. Pass ``False`` to hide either overlay. These APIs also work in
Jupyter and Colab.

Viewer embeds no fonts by default. The native window uses an installed
monospace font and the browser uses its own monospace font. On a machine
without a usable monospace font, the native overlays are unavailable.
Camera logging and image export still work.

FPS measures renderer repaint frequency averaged over half-second windows,
not animation frame rate or GPU timing. Neither overlay requests continuous
repainting. With FPS enabled, one second without activity triggers a one-shot
repaint to show zero FPS. That diagnostic repaint is not counted and does not
renew the idle timer; interaction or scene updates resume statistics. Overlays
are included in viewer screenshots, not ``Scene.to_png``.

Static native viewers are event-driven: interaction, window changes and incoming
commands request repainting, not an idle IPC timer. Animation playback and
automatic rotation still repaint continuously while active.

Camera Interaction
~~~~~~~~~~~~~~~~~~

Scene settings can keep drag rotation while disabling zoom, or automatically
orbit the molecule around the current camera-relative horizontal axis:

.. code-block:: python

   scene.set_zoom_disabled(True)
   scene.set_auto_rotate(True, speed=20.0)

Streaming Updates
-----------------

Use IDs to replace content in a scene, then send the new scene to an existing
viewer:

.. code-block:: python

   scene.set("molecule", next_molecule)
   viewer.update(scene)

``update()`` is intended for live or streaming data where frames are not known
in advance.

For a native dynamic update loop, check the child-process lifecycle explicitly:

.. code-block:: python

   while viewer.is_open():
       # Modify the scene for the next frame.
       viewer.update(scene)

``is_open()`` returns ``False`` when the child exits, including an abnormal exit,
so the script can leave its loop and finish normally without ``keep_alive()``.
It does not listen for Enter and is unavailable in Jupyter or Colab. It does
not terminate the Python process: code after the loop can still run.

Animation Playback
------------------

Use :class:`~cosmol_viewer.Animation` when all frames are available before
playback:

.. code-block:: python

   from cosmol_viewer import Animation, Scene, Viewer

   animation = Animation(interval=0.05, loops=-1, interpolate=False)
   for molecule in molecules:
       frame = Scene()
       frame.add(molecule)
       animation.add_frame(frame)

   Viewer.play(animation, width=800, height=500)

``interval`` is measured in seconds. ``loops=-1`` repeats indefinitely.
``interpolate=True`` interpolates compatible scene frames. A static scene can
be attached with ``set_static_scene()`` for geometry shared by every frame.
Change playback settings after construction with
``animation.set_interval(0.02)``, ``animation.set_loops(3)``, and
``animation.set_interpolate(True)``.

Animation Payloads
------------------

An animation can be serialized for later browser playback:

.. code-block:: python

   from pathlib import Path

   Path("trajectory.cmv").write_text(animation.to_payload(), encoding="utf-8")

The payload contains the animation settings and frames. Use matching package
versions when producing and consuming saved animations.
