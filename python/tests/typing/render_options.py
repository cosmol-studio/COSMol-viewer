from typing_extensions import assert_type

from cosmol_viewer import RenderOptions, Viewer

options = RenderOptions(render_scale=1.5, post_antialiasing="smaa")
assert_type(options.render_scale, float)
assert_type(options.post_antialiasing, str)


def configure(viewer: Viewer) -> None:
    viewer.set_render_options(options)
    viewer.set_render_options(RenderOptions())
