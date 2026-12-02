from typing_extensions import assert_type
from cosmol_viewer import Antialiasing, ImageOptions, Scene


def export(scene: Scene) -> None:
    aa = Antialiasing.supersampling(2)
    assert_type(aa, Antialiasing)
    options = ImageOptions(width=1600, height=1200, background="transparent", antialiasing=aa)
    assert_type(options.width, int)
    assert_type(options.height, int)
    assert_type(scene.to_png(options=options), bytes)
    scene.save_image("figure.png", options=options)
    scene.display(options=options)
