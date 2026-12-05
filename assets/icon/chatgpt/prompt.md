# Prompt for ChatGPT: clean redraw of the tray-weather icon set as one sheet

Attach one file, `input_ref_sheet.png` (next to this file: the four Gemini drafts in a 2 × 2 sheet), and paste the prompt below. ChatGPT's answer is `output_final.png`.

## Prompt

I'm making the application icon for a small Windows weather app. The attached image is a 2 × 2 sheet of four drafts of one icon set, made by another image generator. I like the designs, but the drafts have compression artifacts: speckles, noise and uneven color in areas that should be flat.

Please redraw all four cleanly in ONE new image with the same layout: a square 1024 × 1024 sheet split into a 2 × 2 grid of equal quadrants, each icon in the same quadrant as in the attached sheet. I'll call them by position:
- 1: top left
- 2: top right
- 3: bottom left
- 4: bottom right

Keep each design exactly as it is: the same shapes, proportions, positions, outline thickness and colors. Don't add, remove or restyle anything.

Layout rules:
- Real transparent background for the whole sheet: a PNG with an alpha channel. No background color, no grid lines, borders or frames, and no drop shadows.
- Each icon is centered in its own quadrant and fills most of it, leaving an empty transparent margin of about 6% of the quadrant on every side.
- Nothing crosses the sheet's center lines: there is a clear transparent gap between quadrants.
- No text, letters, numbers or labels anywhere.

Drawing rules:
- Flat vector style: every area is one perfectly uniform solid color. No gradients, noise, grain, texture, shading or lighting effects, except the one light-blue band on the cloud in image 1.
- Crisp, smooth edges with clean anti-aliasing, like an exported SVG.
- Use exactly these colors:
  - Outline on the cloud icons (1 and 2): dark navy `#2B324E`
  - Outline on the sun-only icons (3 and 4): black `#000000`
  - Sun fill: warm yellow-orange `#F4AE33`
  - Cloud fill: white `#FFFFFF`
  - Shade band along the bottom of the cloud (image 1 only): light blue-grey `#C1CDE3`
  - Outer rim on the cloud icons (1 and 2): white `#FFFFFF`

The four icons:
1. **Top left, shown at 256 px:** a white cloud with a thick navy outline in front of a yellow-orange sun with pointed, wavy rays peeking from the upper right. There's a light blue-grey band along the bottom of the cloud, and a white rim around the whole icon's outer edge. Keep all its detail.
2. **Top right, shown at 48 and 32 px:** a white two-bump cloud with an extra-thick navy outline in front of a round yellow-orange sun at the upper right. The sun has a few short, thick rays, and the whole icon has a white rim around its outer edge. Keep it bold and simple. Make the rays solid, thick enough to survive at 32 px, and outlined in navy like the rest.
3. **Bottom left, shown at 24 px:** only the sun, no cloud, no white rim. A round yellow-orange disc with short, thick, blunt rays, the disc and each ray outlined in thick black. Keep the gaps between rays wide.
4. **Bottom right, shown at 16 px:** only the sun, no cloud, no white rim. One solid yellow-orange shape (the disc and rays merged, with no outline between them) inside a single very thick black outer outline. It must read as a bold, simple silhouette.
