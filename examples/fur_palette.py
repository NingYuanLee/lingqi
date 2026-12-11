"""Shared colour correction for the two older, darker profile standing cels."""
import numpy as np


def profile_standing_fur(image):
    """Lift teal fur midtones in premultiplied BGRA; preserve alpha and ink.

    Run on the source keys before baking, so held poses and every adjoining
    transition use the same palette. Do not apply repeatedly to baked atlases.
    """
    result = image.copy()
    alpha = image[:, :, 3:4] / 255
    color = image[:, :, :3] / np.maximum(alpha, .001)
    blue, green, red = color.transpose(2, 0, 1)
    teal = np.clip((np.minimum(blue-red, green-red)-4)/14, 0, 1)
    midtone = np.clip((np.maximum(blue, green)-60)/45, 0, 1)
    weight = (.30 * teal * midtone)[:, :, None]
    result[:, :, :3] = (color + (255-color)*weight) * alpha
    return result
