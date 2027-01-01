.. meta::
   :description: Compose named shapes and configure camera angles, lighting, backgrounds, and depth cueing in COSMol Viewer scenes.

Scenes, Camera, and Lighting
============================

Scene Contents
--------------

Use IDs when a shape must later be replaced or removed:

.. code-block:: python

   from cosmol_viewer import Scene, Sphere

   scene = Scene()
   scene.set("focus", Sphere([0, 0, 0], 1.0).color("#d1495b"))
   scene.set("focus", Sphere([1, 0, 0], 1.2).color("#00798c"))
   scene.remove_shape("focus")

Replacing or removing named content releases its imported source when no other
content in the scene uses it. Selections and other scenes keep their own
references. Failed replacements preserve the old content and ownership.
``recenter_on()`` stores only the center. Once all owners release an import,
passing the CK object again imports its current data.

``add()`` is sufficient for static content that does not need an ID.
``recenter()`` changes the scene center and ``set_scale()`` applies a global
uniform scale.

Reproducible Camera
-------------------

The orbit camera is represented by azimuth, elevation, roll, distance, target,
and vertical field of view:

.. code-block:: python

   scene.set_camera_view(
       azimuth=180,
       elevation=0,
       roll=0,
       distance=32,
       target=[0, 0, 0],
       fov=18,
   )

Use ``rotate_camera()`` for relative changes. ``set_camera_distance()``,
``set_camera_target()``, and ``set_camera_fov()`` preserve the other camera
components.

Perspective is the default. For a parallel view, specify the vertical span
in world units after scene scaling. Width follows the viewport aspect ratio.

.. code-block:: python

   scene.set_camera_view(distance=15, orthographic=True, ortho_height=13.45)
   scene.set_orthographic(False)  # Return to perspective.
   scene.set_orthographic(True)   # Match the framing at the target.

In orthographic mode the wheel adjusts the span. Distance affects clipping,
and the field of view is retained for the next perspective view. To change
the span without changing the pose, use ``scene.set_orthographic(True, 10.0)``.

For a native interactive viewer, camera parameter logging prints a compact
parameter line whenever the camera moves:

.. code-block:: python

   from cosmol_viewer import Viewer

   viewer = Viewer.show(scene, width=800, height=500)
   viewer.camera_parameter_logging(True)

Logging is disabled by default. Native viewers log to the terminal;
notebook viewers log to the browser console. To display the parameters in the
viewport instead, call ``viewer.show_camera_parameters(True)``.

Background and Depth Cueing
---------------------------

.. code-block:: python

   scene.set_background_color("#021529")
   scene.set_depth_cue(True)
   scene.set_depth_cue_range(0.3, 1.0)

Depth cueing fades distant fragments toward the scene background by default.
It is disabled initially; its default fractional range is ``0.5..1.0``.
Use ``set_depth_cue_color()`` to choose a different cue color. Transparent
interactive canvases are enabled with ``set_transparent_background(True)``;
static exports can independently request a transparent output background.

To anchor the range to a ligand instead of the whole scene's bounding box:

.. code-block:: python

   center = [12.5, 23.8, 35.6]  # Original molecular coordinates.
   scene.recenter(center)
   scene.set_depth_cue(True)
   scene.set_depth_cue_relative_to(center, 5.0, 20.0)

Offsets are signed distances along the camera's viewing direction, in input
coordinate units (typically angstroms). Here, fading starts 5 units behind the
point and reaches the cue color at 20 units. Negative offsets start in front of
the point. Scene scale is applied automatically; camera movement and additional
distant objects do not change the reference-relative distances.

The point is fixed; update it when an animated ligand moves. Calling
``set_depth_cue_range()`` switches back to scene fractions. Neither range setter
enables depth cueing. All coordinates and offsets must be finite, ``start < end``,
and scene scale must be finite and positive. Depth cueing changes geometry color;
it does not change opacity or fade silhouette outlines.

Lighting
--------

.. code-block:: python

   scene.set_lighting(
       ambient=0.55,
       diffuse=0.65,
       specular=1.0,
       intensity=1.0,
       color="#fff7f7",
   )

These values approximate the renderer defaults (the default light color is
stored as floating-point RGB ``[1.0, 0.97, 0.97]``).
``set_ambient_light()``,
``set_light_intensity()``, and ``set_light_color()`` update individual terms.

Multishadow
-----------

Enable ambient occlusion to darken creases, overlapping ribbons, and pockets.
The renderer samples light from multiple directions. Opaque geometry casts
shadows, and visible surfaces receive them.

.. code-block:: python

   scene.set_multishadow(directions=32)
   scene.set_lighting(ambient=1.0, diffuse=0.0, specular=0.0)
   scene.save_image("soft-light.png", width=1200, height=900)

The feature is off by default. The same setting works in a window, a notebook,
and offscreen export. Use ``scene.set_multishadow(False)`` to disable it. The
direction count defaults to 32 and accepts 8–64. Fewer directions reduce GPU work
when geometry changes every frame. Camera motion reuses the shadow maps.
