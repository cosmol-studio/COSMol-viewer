from cosmol_viewer import Scene


def configure(scene: Scene) -> None:
    scene.set_depth_cue_relative_to([12.5, 23.8, 35.6], -5.0, 15.0)
    scene.set_depth_cue_relative_to((12.5, 23.8, 35.6), 5.0, 20.0)
