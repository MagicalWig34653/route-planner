// One state of a page on every size: nothing sticks out, everything can be hit with a finger.
// SHOTS=folder saves pictures as well.
import { expect, test, type Person } from './service';

/** Width, height, how much larger the text is. The normal size comes last and stays. */
const SIZES = [[390, 844, 2], [320, 640, 1], [390, 844, 1], [820, 1180, 1], [1280, 800, 1]] as const;

/** within: the part that is looked at when it is not a sheet or a page of its own. */
export async function look(person: Person, name: string, within?: string) {
  const { page } = person;
  for (const [width, height, zoom] of SIZES) {
    await page.setViewportSize({ width, height });
    await page.evaluate((zoom) => (document.documentElement.style.fontSize = zoom === 1 ? '' : `${zoom * 106.25}%`), zoom);
    await page.evaluate(() => new Promise((next) => requestAnimationFrame(() => requestAnimationFrame(next)))); // the layout follows
    // (A switch is drawn small but hit all around it.)
    const measure = () => page.evaluate((within) => {
      const layer = (within ? document.querySelector(within) : null) ?? document.querySelector('dialog[open]') ?? [...document.querySelectorAll('.page')].at(-1) ?? document.body;
      const parts = (what: string) => [...layer.querySelectorAll<HTMLInputElement>(what)].filter((e) => !e.disabled && e.checkVisibility({ visibilityProperty: true }));
      return {
        sticksOut: layer.scrollWidth > layer.clientWidth,
        small: parts('button, input:not([type=radio]):not([role=switch]):not([aria-hidden]), li a').filter((e) => e.getBoundingClientRect().height < 44).map((e) => e.outerHTML.slice(0, 120)),
        squeezed: parts('button').filter((e) => e.scrollWidth > e.clientWidth + 1).map((e) => e.outerHTML.slice(0, 120)),
        nameless: parts('button, input:not([aria-hidden])').filter((e) => !e.textContent && !e.getAttribute('aria-label') && !e.labels?.length).length,
      };
    }, within);
    // A page that is built differently on phones follows its new width a moment later on a busy computer.
    await expect.poll(measure, `${name} at ${width}${zoom === 1 ? '' : ', large text'}`).toEqual({ sticksOut: false, small: [], squeezed: [], nameless: 0 });
    if (!process.env.SHOTS || test.info().project.name !== 'desktop' || width === 320 || zoom !== 1) continue;
    for (const colorScheme of ['light', 'dark'] as const) {
      await page.emulateMedia({ colorScheme });
      // The whole page, not only what fits on the screen.
      await page.waitForTimeout(150); // colours pass from element to element
      const tall = await page.evaluate(() => (document.querySelector('dialog[open]') ? 0 : ([...document.querySelectorAll('.page')].at(-1)?.scrollHeight ?? 0)));
      await page.setViewportSize({ width, height: Math.max(height, tall) });
      // A map draws anew after a change of colours: the picture waits until its lines are there.
      await expect(page.locator('[data-map=loading]')).toHaveCount(0, { timeout: 30_000 });
      await page.screenshot({ path: `${process.env.SHOTS}/${name}-${width}-${colorScheme}.png`, animations: 'disabled' });
    }
  }
}
