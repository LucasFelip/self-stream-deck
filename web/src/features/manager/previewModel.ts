/**
 * How the panel of a phone of a given size lays out the Apps page, without being that phone: the same functions the panel uses, fed
 * with the room its pager has there (`web/e2e/manager.e2e.cjs` checks the two against each other).
 */
import { appsLayout, measure, type AppsFit, type Base } from '../deck/layout';

export type Orientation = 'landscape' | 'portrait';

/** The phone the preview stands for, held each way. */
export const SCREENS: Record<Orientation, { width: number; height: number }> = {
  landscape: { width: 915, height: 412 },
  portrait: { width: 412, height: 915 },
};

// the same sizes as style.css: the rail on the left in landscape; the bar at the bottom and the strip of the gear on top in portrait
export const RAIL_W = 72;
export const BAR_H = 56;
export const STRIP_H = 44;

/** The room of the pager on that screen. */
export function pagerRoom(orientation: Orientation): { width: number; height: number } {
  const { width, height } = SCREENS[orientation];
  return orientation === 'landscape' ? { width: width - RAIL_W, height } : { width, height: height - BAR_H - STRIP_H };
}

export function previewLayout(keys: number, orientation: Orientation): { base: Base; fit: AppsFit } {
  const base = measure({ ...pagerRoom(orientation), safeLeft: 0, safeRight: 0, safeBottom: 0 });
  return { base, fit: appsLayout(keys, base, orientation === 'landscape') };
}
