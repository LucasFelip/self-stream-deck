/** A picture the person chose, turned into the square PNG the PC keeps: whole, centred and never stretched. */

export const ACCEPT = '.png,.jpg,.jpeg,.webp,.ico';
const MAX_SIDE = 256;
const MAX_BYTES = 256 * 1024;
const MAX_SOURCE_BYTES = 15 * 1024 * 1024;

export interface Placement { side: number; x: number; y: number; width: number; height: number }

/** Where a picture of this size goes in a square of up to `max` px: as large as it fits, never larger than it is, centred. */
export function placeInSquare(width: number, height: number, max = MAX_SIDE): Placement {
  const longest = Math.max(width, height);
  const side = Math.min(max, longest);
  const fit = (length: number) => Math.max(1, Math.round((length * side) / longest));
  const [w, h] = [fit(width), fit(height)];
  return { side, x: Math.floor((side - w) / 2), y: Math.floor((side - h) / 2), width: w, height: h };
}

const BROKEN = 'Não foi possível ler esta imagem. Escolha um arquivo PNG, JPG, WebP ou ICO que abra normalmente.';

async function decoded(file: File): Promise<HTMLImageElement> {
  const address = URL.createObjectURL(file);
  try {
    const image = new Image();
    image.src = address;
    await image.decode();
    if (!image.naturalWidth || !image.naturalHeight) throw new Error(BROKEN);
    return image;
  } catch {
    throw new Error(BROKEN);
  } finally {
    URL.revokeObjectURL(address);
  }
}

const encode = (canvas: HTMLCanvasElement): Promise<Blob | null> => new Promise((resolve) => canvas.toBlob(resolve, 'image/png'));

/** The PNG to send, or an error whose message is for the person. */
export async function toIcon(file: File): Promise<Blob> {
  if (!/\.(png|jpe?g|webp|ico)$/i.test(file.name)) throw new Error('Escolha uma imagem PNG, JPG, WebP ou ICO.');
  if (file.size > MAX_SOURCE_BYTES) throw new Error('A imagem passa de 15 MB. Escolha uma menor.');
  const image = await decoded(file);
  // a very detailed picture may pass the size the PC keeps: then it goes smaller
  for (const max of [MAX_SIDE, 192, 128, 96]) {
    const place = placeInSquare(image.naturalWidth, image.naturalHeight, max);
    const canvas = document.createElement('canvas');
    canvas.width = place.side;
    canvas.height = place.side;
    const context = canvas.getContext('2d');
    if (!context) break;
    context.imageSmoothingQuality = 'high';
    context.drawImage(image, place.x, place.y, place.width, place.height);
    const png = await encode(canvas);
    if (png && png.size <= MAX_BYTES) return png;
  }
  throw new Error('Não foi possível preparar esta imagem.');
}
