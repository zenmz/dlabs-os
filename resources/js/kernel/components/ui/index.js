// @dlabsos/ui barrel: plugins/widgets import primitives from here and never copy its CSS.
// Additive and backward-compatible (stable platform API). Layout: primitives/, layout/, feedback/.

// --- Layout / containers ---
export { default as Sidebar } from './layout/Sidebar.svelte';
export { default as NavItem } from './layout/NavItem.svelte';
export { default as SidebarProfile } from './layout/SidebarProfile.svelte';
export { default as PageHeader } from './layout/PageHeader.svelte';
export { default as SettingsList } from './layout/SettingsList.svelte';
export { default as List } from './layout/SettingsList.svelte'; // alias: <List> = <SettingsList> (.dlabsos-list)
export { default as Row } from './layout/Row.svelte';
export { default as ListPane } from './layout/ListPane.svelte';
export { default as ListSection } from './layout/ListSection.svelte';
export { default as Split } from './layout/Split.svelte';
export { default as Content } from './layout/Content.svelte';
export { default as Card } from './layout/Card.svelte';
export { default as Tabs } from './layout/Tabs.svelte';
export { default as Toolbar } from './layout/Toolbar.svelte';
export { default as Table } from './layout/Table.svelte';
export { default as Menu } from './layout/Menu.svelte';
export { default as ListBox } from './layout/ListBox.svelte';
export { default as ListItem } from './layout/ListItem.svelte';
export { default as Divider } from './layout/Divider.svelte';
export { default as Accordion } from './layout/Accordion.svelte';
export { default as TreeView } from './layout/TreeView.svelte';
export { default as SplitPane } from './layout/SplitPane.svelte';
export { default as Breadcrumb } from './layout/Breadcrumb.svelte';
export { default as Pagination } from './layout/Pagination.svelte';
export { default as PropertyGrid } from './layout/PropertyGrid.svelte';
export { default as DataGrid } from './layout/DataGrid.svelte';
export { default as ToolWindow } from './layout/ToolWindow.svelte';
export { default as Wizard } from './layout/Wizard.svelte';
export { default as Grid } from './layout/Grid.svelte';
export { default as GridItem } from './layout/GridItem.svelte';
export { default as Stack } from './layout/Stack.svelte';
export { default as Carousel } from './layout/Carousel.svelte';
export { default as VirtualList } from './layout/VirtualList.svelte';
export { default as Dock } from './layout/Dock.svelte';
export { default as DockPanel } from './layout/DockPanel.svelte';
export { default as DataGridVirtual } from './layout/DataGridVirtual.svelte';
export { default as Kanban } from './layout/Kanban.svelte';
export { default as Calendar } from './layout/Calendar.svelte';
export { default as FloatingPanel } from './layout/FloatingPanel.svelte';
export { default as DockLayout } from './layout/DockLayout.svelte';
export { default as Scheduler } from './layout/Scheduler.svelte';
export { default as Modal } from './layout/Modal.svelte';
export { default as DialogHeader } from './layout/DialogHeader.svelte';
export { default as DialogContent } from './layout/DialogContent.svelte';
export { default as DialogFooter } from './layout/DialogFooter.svelte';
export { default as WindowChrome } from './layout/WindowChrome.svelte';
export { default as StatTile } from './layout/StatTile.svelte';
export { default as WidgetCard } from './layout/WidgetCard.svelte';

// --- Primitives / form controls ---
export { default as Button } from './primitives/Button.svelte';
export { default as ButtonGroup } from './primitives/ButtonGroup.svelte';
export { default as PickerButton } from './primitives/PickerButton.svelte';
export { default as Input } from './primitives/Input.svelte';
export { default as PinInput } from './primitives/PinInput.svelte';
export { default as Textarea } from './primitives/Textarea.svelte';
export { default as Select } from './primitives/Select.svelte';
export { default as Checkbox } from './primitives/Checkbox.svelte';
export { default as Radio } from './primitives/Radio.svelte';
export { default as Toggle } from './primitives/Toggle.svelte';
export { default as LiquidGlassDefs } from './primitives/LiquidGlassDefs.svelte';
export { default as Slider } from './primitives/Slider.svelte';
export { default as Stepper } from './primitives/Stepper.svelte';
export { default as Field } from './primitives/Field.svelte';
export { default as Icon } from './primitives/Icon.svelte';
export { default as SegmentedControl } from './primitives/SegmentedControl.svelte';
export { default as DatePicker } from './primitives/DatePicker.svelte';
export { default as FileDropzone } from './primitives/FileDropzone.svelte';
export { default as CodeEditor } from './primitives/CodeEditor.svelte';
export { default as ColorPicker } from './primitives/ColorPicker.svelte';
export { default as Rating } from './primitives/Rating.svelte';
export { default as RichTextEditor } from './primitives/RichTextEditor.svelte';
export { default as Combobox } from './primitives/Combobox.svelte';
export { default as DateRangePicker } from './primitives/DateRangePicker.svelte';
export { default as MediaPlayer } from './primitives/MediaPlayer.svelte';

// --- Feedback / indicators ---
export { default as Badge } from './feedback/Badge.svelte';
export { default as Tag } from './feedback/Tag.svelte';
export { default as Muted } from './feedback/Muted.svelte';
export { default as SectionTitle } from './feedback/SectionTitle.svelte';
export { default as StatusDot } from './feedback/StatusDot.svelte';
export { default as StatusText } from './feedback/StatusText.svelte';
export { default as Spinner } from './feedback/Spinner.svelte';
export { default as ProgressBar } from './feedback/ProgressBar.svelte';
export { default as Chart } from './feedback/Chart.svelte';
export { default as Sparkline } from './feedback/Sparkline.svelte';
export { default as Gauge } from './feedback/Gauge.svelte';
export { default as Alert } from './feedback/Alert.svelte';
export { default as EmptyState } from './feedback/EmptyState.svelte';
export { default as Tooltip } from './feedback/Tooltip.svelte';
export { default as Kbd } from './feedback/Kbd.svelte';
export { default as Chip } from './feedback/Chip.svelte';
export { default as Popover } from './feedback/Popover.svelte';
export { default as Avatar } from './feedback/Avatar.svelte';
export { default as Skeleton } from './feedback/Skeleton.svelte';
export { default as Meter } from './feedback/Meter.svelte';
export { default as CodeBlock } from './feedback/CodeBlock.svelte';
export { default as CommandPalette } from './feedback/CommandPalette.svelte';
export { default as ContextMenu } from './feedback/ContextMenu.svelte';
export { default as DropdownMenu } from './feedback/DropdownMenu.svelte';
export { default as Timeline } from './feedback/Timeline.svelte';
export { default as Toaster } from './feedback/Toaster.svelte';
export { default as DiagramView } from './feedback/DiagramView.svelte';
export { default as Thumbnail } from './feedback/Thumbnail.svelte';
export { default as MediaViewer } from './feedback/MediaViewer.svelte';
export { default as MessageBubble } from './feedback/MessageBubble.svelte';
export { default as DateSeparator } from './feedback/DateSeparator.svelte';
export { default as DocumentPreview } from './feedback/DocumentPreview.svelte';
export { hydrateDiagrams } from './feedback/hydrateDiagrams.js';

// --- Brand (from kernel/components) ---
export { default as DlabsLogo } from '../DlabsLogo.svelte';
export { default as BrandBackdrop } from '../BrandBackdrop.svelte';

// --- Helper (re-exported from @dlabsos/shared) ---
export { resolveIcon, ICONS } from '../icons.js';

// --- Diagram (render functions in kernel/lib/diagram.js) ---
export { renderDiagramSvg } from '../../lib/diagram.js';

// --- Navigation history (drives PageHeader canBack/canForward) ---
export { createNavHistory } from '../../lib/navHistory.js';
