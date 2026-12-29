#!/usr/bin/env python3
"""Draws the pictures of the "epic" theme into crates/app/images: python3 tools/draw-theme.py

They are made from noise and simple shapes only and hold nothing of the game. Needs numpy and Pillow."""
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

OUT = Path(__file__).resolve().parent.parent / "crates/app/images"
random = np.random.default_rng(2)


def noise(height, width, long, wide, rough=1.6):
    """Seamless noise from 0 to 1. `long` and `wide` stretch it."""
    y, x = np.fft.fftfreq(height)[:, None] * height * long, np.fft.fftfreq(width)[None, :] * width * wide
    strength = 1 / (1 + np.hypot(x, y)) ** rough
    strength[0, 0] = 0
    field = np.fft.ifft2(np.fft.fft2(random.standard_normal((height, width))) * strength).real
    low, high = np.percentile(field, [1, 99])
    return np.clip((field - low) / (high - low), 0, 1)


def save(name, picture):
    picture.save(OUT / name, optimize=True)
    print(name, picture.size, (OUT / name).stat().st_size // 1024, "KB")


def stone():
    """Worn stone with streaks that run down, as light and shade to lay over any colour."""
    size = 384
    streaks, clouds, grain = noise(size, size, 5, 0.7, 1.5), noise(size, size, 1, 1, 2.2), noise(size, size, 1, 1, 0.5)
    light = 0.5 * streaks + 0.4 * clouds + 0.1 * grain
    shade = np.clip((light - 0.5) * 2, -1, 1)
    picture = np.zeros((size, size, 2), np.uint8)
    picture[..., 0] = np.where(shade > 0, 235, 0)
    picture[..., 1] = np.round(np.abs(shade) * np.where(shade > 0, 26, 130) / 2) * 2
    save("stone.png", Image.fromarray(picture, "LA"))


def gold():
    """Beaten gold for the plate behind a title."""
    height, width = 72, 640
    leaf, spots = noise(height, width, 3, 0.35, 1.3), noise(height, width, 1, 0.12, 1.9)
    x, y = np.linspace(-1, 1, width)[None, :], np.linspace(-1, 1, height)[:, None]
    light = 0.62 + 0.3 * (leaf - 0.5) + 0.32 * (spots - 0.5) - 0.34 * np.abs(x) ** 5 - 0.2 * np.abs(y) ** 3
    steps = np.array([[62, 44, 18], [138, 104, 48], [205, 176, 100], [240, 224, 160]], float)
    at = np.clip(light, 0, 0.999) * 3
    low, part = at.astype(int), (at % 1)[..., None]
    picture = steps[low] * (1 - part) + steps[low + 1] * part
    save("gold.png", Image.fromarray(picture.astype(np.uint8), "RGB").quantize(96, dither=Image.Dither.NONE))


def halo():
    """A gilded sun as painted behind a saint on an old wall, half worn off."""
    size, big = 560, 1680
    shape = Image.new("L", (big, big))
    draw, middle = ImageDraw.Draw(shape), big / 2
    ring = lambda radius, width, light: draw.ellipse([middle - radius, middle - radius, middle + radius, middle + radius], outline=light, width=width)
    for index in range(32):
        angle, is_long = index * np.pi / 16, index % 4 == 0
        reach = 820 if index % 8 == 0 else 720 if is_long else 600 if index % 2 == 0 else 545
        half = 0.034 if is_long else 0.016
        points = [(480, -half), (reach, 0), (480, half)]
        draw.polygon([(middle + r * np.cos(angle + a), middle + r * np.sin(angle + a)) for r, a in points], fill=210)
    ring(470, 12, 255)
    ring(440, 5, 200)
    ring(330, 4, 120)
    for index in range(48):
        angle = index * np.pi / 24
        x, y = middle + 455 * np.cos(angle), middle + 455 * np.sin(angle)
        draw.ellipse([x - 5, y - 5, x + 5, y + 5], fill=230)
    lines = np.asarray(shape.resize((size, size), Image.Resampling.LANCZOS), float) / 255
    y, x = np.mgrid[-1:1:size * 1j, -1:1:size * 1j]
    radius = np.hypot(x, y)
    wash = np.clip(1 - np.abs(radius - 0.36) / 0.24, 0, 1) * 0.42
    worn = np.clip(noise(size, size, 1, 1, 1.7) * 1.9 - 0.45, 0, 1)
    alpha = np.clip(lines * (0.35 + 0.65 * worn) + wash * worn, 0, 1) * np.clip((1.02 - radius) * 6, 0, 1)
    light = noise(size, size, 1, 1, 1.4)[..., None]
    colour = np.array([150, 108, 42]) * (1 - light) + np.array([232, 200, 116]) * light
    picture = np.dstack([np.round(colour / 8) * 8, np.round(alpha * 255 / 6) * 6]).clip(0, 255).astype(np.uint8)
    save("halo.png", Image.fromarray(picture, "RGBA"))


def corner():
    """The fitting at the top left corner of a frame. The others are its mirror images."""
    size, big = 64, 512
    shape = Image.new("L", (big, big))
    draw = ImageDraw.Draw(shape)
    draw.rectangle([0, 0, 300, 26], fill=255)
    draw.rectangle([0, 0, 26, 300], fill=255)
    draw.polygon([(300, 0), (380, 13), (300, 26)], fill=255)
    draw.polygon([(0, 300), (13, 380), (26, 300)], fill=255)
    draw.rectangle([0, 0, 112, 112], fill=255)
    draw.rectangle([26, 26, 86, 86], fill=70)
    draw.polygon([(56, 32), (80, 56), (56, 80), (32, 56)], fill=255)
    for x, y in ((190, 62), (62, 190)):
        draw.ellipse([x - 40, y - 40, x + 40, y + 40], outline=235, width=14)
        draw.ellipse([x - 13, y - 13, x + 13, y + 13], fill=235)
    small = shape.resize((size, size), Image.Resampling.LANCZOS)
    alpha = np.asarray(small, float) / 255
    raised = np.asarray(small.filter(ImageFilter.GaussianBlur(1.2)), float) / 255
    light = np.clip(0.62 + (raised - np.roll(raised, (1, 1), (0, 1))) * 1.5, 0.15, 1)[..., None]
    colour = np.array([58, 44, 24]) * (1 - light) + np.array([206, 172, 104]) * light
    save("corner.png", Image.fromarray(np.dstack([colour, alpha * 255]).clip(0, 255).astype(np.uint8), "RGBA"))


OUT.mkdir(exist_ok=True)
for draw in (stone, gold, halo, corner):
    draw()
