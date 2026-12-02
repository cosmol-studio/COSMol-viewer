import os
import struct
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import cosmol_viewer as cv


class ImageOptionsTests(unittest.TestCase):
    @unittest.skipUnless(os.environ.get("COSMOL_VIEWER_TEST_IMAGE_OPTIONS") == "1", "requires OpenGL; set COSMOL_VIEWER_TEST_IMAGE_OPTIONS=1")
    def test_msaa_with_global_and_scoped_silhouettes_survives_isolation(self):
        options = cv.ImageOptions(width=96, height=80, background="transparent",
                                  antialiasing=cv.Antialiasing.msaa(4))
        for scoped in (False, True):
            with self.subTest(scoped=scoped):
                scene = cv.Scene()
                sphere = cv.Sphere([0, 0, 0], 1).opacity(0.45)
                if scoped:
                    sphere.silhouettes("#FF00FF", 3)
                else:
                    scene.set_silhouettes(color="#FF00FF", width=3)
                scene.add(sphere)
                with patch.dict(os.environ, {"COSMOL_VIEWER_RENDER_ISOLATED": "0"}):
                    expected = scene.to_png(options=options)
                with patch.dict(os.environ, {"COSMOL_VIEWER_RENDER_ISOLATED": "1"}):
                    self.assertEqual(scene.to_png(options=options), expected)

    def test_validation_and_conflicting_arguments(self):
        for samples in (0, 1, 3, 17):
            with self.assertRaises(ValueError):
                cv.Antialiasing.msaa(samples)
        for scale in (0, 1, 5):
            with self.assertRaises(ValueError):
                cv.Antialiasing.supersampling(scale)
        with self.assertRaises(ValueError):
            cv.ImageOptions(width=0)
        options = cv.ImageOptions(width=32, height=24)
        self.assertEqual((options.width, options.height), (32, 24))
        for arguments in ({"width": 32}, {"height": 24}, {"background": "scene"}):
            with self.assertRaises(TypeError):
                cv.Scene().to_png(options=options, **arguments)

    @unittest.skipUnless(os.environ.get("COSMOL_VIEWER_TEST_IMAGE_OPTIONS") == "1", "requires OpenGL; set COSMOL_VIEWER_TEST_IMAGE_OPTIONS=1")
    def test_quality_and_isolated_transport(self):
        scene = cv.Scene()
        scene.add(cv.Sphere([0, 0, 0], 1))
        options = cv.ImageOptions(width=96, height=80, background="transparent",
                                  antialiasing=cv.Antialiasing.supersampling(2))
        with patch.dict(os.environ, {"COSMOL_VIEWER_RENDER_ISOLATED": "0", "COSMOL_VIEWER_OFFSCREEN_SAMPLES": "16"}):
            expected = scene.to_png(options=options)
        self.assertEqual(struct.unpack(">II", expected[16:24]), (96, 80))
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "quality.png"
            with patch.dict(os.environ, {"COSMOL_VIEWER_RENDER_ISOLATED": "1"}):
                scene.save_image(path, options=options)
                isolated = scene.to_png(options=options)
            self.assertEqual(path.read_bytes(), expected)
            self.assertEqual(isolated, expected)
