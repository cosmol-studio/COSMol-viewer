.. meta::
   :description: Export opaque or transparent PNG images, render in memory, and display molecular scenes in notebooks and headless environments.

Static and Offscreen Rendering
==============================

Save a PNG
----------

Static output belongs to :class:`~cosmol_viewer.Scene` and does not require a
visible :class:`~cosmol_viewer.Viewer`:

.. code-block:: python

   scene.save_image("figure.png", width=1600, height=1000)

The output uses the scene background unless ``background`` overrides it:

.. code-block:: python

   scene.save_image("white.png", background="#ffffff")
   scene.save_image("transparent.png", background="transparent")

Image Quality Options
---------------------

Use reusable ``ImageOptions`` for explicit final-image settings:

.. code-block:: python

   from cosmol_viewer import ImageOptions, Antialiasing

   options = ImageOptions(
       width=2400,
       height=1800,
       background="transparent",
       antialiasing=Antialiasing.supersampling(2),
   )
   scene.save_image("figure.png", options=options)
   png = scene.to_png(options=options)
   scene.display(options=options)

``ImageOptions`` is immutable. Its defaults are 800x600 pixels, the scene's
background, and automatic antialiasing. Do not combine ``options`` with the
legacy ``width``, ``height`` or ``background`` arguments; conflicting arguments
raise ``TypeError``. Calls without options keep their existing defaults,
including the 1200x900 default for ``display()``.

Choose one antialiasing mode:

* ``Antialiasing.auto()`` selects up to four MSAA samples on hardware, or one
  sample on software renderers, subject to backend support. The silhouette
  path does not use MSAA; use supersampling to smooth outlines.
* ``Antialiasing.none()`` disables antialiasing.
* ``Antialiasing.msaa(4)`` requests exactly 2, 4, 8 or 16 samples. Unsupported
  sampling or a scene with silhouettes raises a rendering error.
* ``Antialiasing.supersampling(2)`` renders at 2, 3 or 4 times the output width
  and height, then downsamples. A scale of 2 processes four times as many pixels;
  the returned image retains the requested dimensions. This also smooths
  silhouettes and transparent edges, and keeps outline widths in output pixels.

Explicit options ignore ``COSMOL_VIEWER_OFFSCREEN_SAMPLES``. They are preserved
when rendering in an isolated process. These settings control the existing
OpenGL renderer; they do not enable ray tracing.

The Rust Scene exposes the same operations and configuration:

.. code-block:: rust

   use cosmol_viewer::{Antialiasing, ImageBackground, ImageOptions};

   let options = ImageOptions::new(2400, 1800)
       .background(ImageBackground::Transparent)
       .antialiasing(Antialiasing::supersampling(2)?);
   scene.save_image("figure.png", &options)?;
   let png = scene.to_png(&options)?;
   // Pass None for default image options.
   scene.save_image("default.png", None)?;

PNG Bytes
---------

Use ``to_png()`` for web responses, archives, and in-memory workflows:

.. code-block:: python

   png = scene.to_png(width=1200, height=800, background="transparent")
   assert png.startswith(b"\x89PNG")

Notebook Display
----------------

``display()`` renders the same static PNG and passes it to ``IPython.display``:

.. code-block:: python

   scene.display(width=1200, height=800)

It is intentionally different from ``Viewer.show()``: ``display()`` produces
a static image, while ``Viewer.show()`` creates an interactive canvas.

Headless Environments
---------------------

On Linux without ``DISPLAY`` or Wayland, the renderer uses headless EGL. Google
Colab automatically renders in an isolated software-GL child process so a
native driver failure cannot restart the notebook kernel. No Colab-specific
environment setup is required.

The following environment variables remain available for diagnostics and
explicit overrides:

``COSMOL_VIEWER_RENDER_ISOLATED``
   Force or disable isolated Python image rendering.

``COSMOL_VIEWER_OFFSCREEN_SAMPLES``
   Override the offscreen sample count for calls without explicit options.
   Software renderers default to one
   sample; hardware renderers default to four.

``LIBGL_ALWAYS_SOFTWARE`` and ``GALLIUM_DRIVER``
   Select Mesa software rendering behavior on Linux. Colab supplies safe
   defaults inside its child renderer without modifying the notebook process.
