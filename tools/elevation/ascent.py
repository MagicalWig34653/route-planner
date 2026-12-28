"""Total ascent of a height profile."""

import math

EARTH_M = 6371008.8


def distance_m(a, b):
    """Great-circle distance between (lon, lat, ...) points."""
    lat1, lat2 = math.radians(a[1]), math.radians(b[1])
    h = (math.sin((lat2 - lat1) / 2) ** 2
         + math.cos(lat1) * math.cos(lat2) * math.sin(math.radians(b[0] - a[0]) / 2) ** 2)
    return 2 * EARTH_M * math.asin(math.sqrt(h))


def resample(points, step_m):
    """(lon, lat, ele) at even spacing; ele is interpolated, None stays None."""
    out, carry = [tuple(points[0])], 0.0
    for a, b in zip(points, points[1:]):
        length = distance_m(a, b)
        at = step_m - carry
        while at <= length:
            t = at / length
            ele = None if a[2] is None or b[2] is None else a[2] + t * (b[2] - a[2])
            out.append((a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1]), ele))
            at += step_m
        carry = length - (at - step_m)
    return out


def smooth(values, half_width):
    """Running mean over 2 * half_width + 1 samples, shorter at the ends."""
    total = [0.0]
    for value in values:
        total.append(total[-1] + value)
    count = len(values)
    return [(total[min(count, i + half_width + 1)] - total[max(0, i - half_width)])
            / (min(count, i + half_width + 1) - max(0, i - half_width)) for i in range(count)]


def ascent_m(heights, threshold_m):
    """Sum of climbs, ignoring ups and downs smaller than the threshold."""
    if not heights:
        return 0.0
    total, low, high, climbing = 0.0, heights[0], heights[0], False
    for h in heights:
        if climbing:
            if h > high:
                high = h
            elif high - h >= threshold_m:
                total += high - low
                low, climbing = h, False
        else:
            if h < low:
                low = h
            elif h - low >= threshold_m:
                high, climbing = h, True
    return total + (high - low if climbing else 0.0)


def combine(ground, network, jump_m):
    """Terrain height, except where the road is far above or below it (tunnel, bridge)."""
    return [n if n is not None and abs(g - n) > jump_m else g for g, n in zip(ground, network)]
