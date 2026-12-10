"""Interactive quality configuration validates before sending renderer requests."""
import unittest

from cosmol_viewer import RenderOptions


class RenderOptionsTests(unittest.TestCase):
    def test_defaults_and_independent_controls(self):
        defaults = RenderOptions()
        self.assertEqual(defaults.render_scale, 1)
        self.assertEqual(defaults.post_antialiasing, "none")
        options = RenderOptions(render_scale=1.5, post_antialiasing="smaa")
        self.assertEqual(options.render_scale, 1.5)
        self.assertEqual(options.post_antialiasing, "smaa")
        with self.assertRaises(AttributeError):
            options.render_scale = 2

    def test_invalid_configuration(self):
        for scale in [0, 0.5, 4.1, float("nan"), float("inf")]:
            with self.subTest(scale=scale), self.assertRaises(ValueError):
                RenderOptions(render_scale=scale)
        with self.assertRaises(ValueError):
            RenderOptions(post_antialiasing="fxaa")
        with self.assertRaises(TypeError):
            RenderOptions(render_scale="2")


if __name__ == "__main__":
    unittest.main()
