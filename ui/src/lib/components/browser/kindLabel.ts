import { t } from '../../i18n/index.svelte';
import { kindOfName } from '../../util/filetypes';
import { extension, type Node } from '../../util/tree';

/** "Imagen JPEG", "Carpeta", "Código fuente TS"… */
export function kindLabel(n: Node): string {
  const k = kindOfName(n.name, n.isDir);
  const base = t(`kind.${k}` as 'kind.doc');
  if (k === 'folder' || k === 'pdf') return base;
  const ext = extension(n.name).toUpperCase();
  return ext ? t('kind.withExt', { kind: base, ext }) : base;
}
