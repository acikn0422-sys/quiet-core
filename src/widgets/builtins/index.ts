import { codecInfo } from './CodecInfo';
import { libraryStats } from './LibraryStats';
import { createWidgetRegistry } from '../registry';
/** Add trusted static definitions here. AppShell never names a widget. */
export const builtinWidgets = Object.freeze([codecInfo, libraryStats]);
export const widgetRegistry = createWidgetRegistry(builtinWidgets);
