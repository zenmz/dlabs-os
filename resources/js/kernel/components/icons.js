// Maps semantic icon keys (in plugin manifest.json / widgets) to Lucide components, so dock and widget icons stay consistent.
import Database from '@lucide/svelte/icons/database';
import Globe from '@lucide/svelte/icons/globe';
import Puzzle from '@lucide/svelte/icons/puzzle';
import Server from '@lucide/svelte/icons/server';
import HardDrive from '@lucide/svelte/icons/hard-drive';
import MemoryStick from '@lucide/svelte/icons/memory-stick';
import AppWindow from '@lucide/svelte/icons/app-window';
import Settings from '@lucide/svelte/icons/settings';
import Palette from '@lucide/svelte/icons/palette';
import Bot from '@lucide/svelte/icons/bot';
import DollarSign from '@lucide/svelte/icons/dollar-sign';
import Gauge from '@lucide/svelte/icons/gauge';
import History from '@lucide/svelte/icons/history';
import Brain from '@lucide/svelte/icons/brain';
import Drama from '@lucide/svelte/icons/drama';
import Plus from '@lucide/svelte/icons/plus';
import ChevronDown from '@lucide/svelte/icons/chevron-down';
import ChevronRight from '@lucide/svelte/icons/chevron-right';
import MessageCircle from '@lucide/svelte/icons/message-circle';
import SlidersHorizontal from '@lucide/svelte/icons/sliders-horizontal';
import User from '@lucide/svelte/icons/user';
import Lock from '@lucide/svelte/icons/lock';
import ChevronLeft from '@lucide/svelte/icons/chevron-left';
import Copy from '@lucide/svelte/icons/copy';
import X from '@lucide/svelte/icons/x';
import Video from '@lucide/svelte/icons/video';
import VideoOff from '@lucide/svelte/icons/video-off';
import Mic from '@lucide/svelte/icons/mic';
import MicOff from '@lucide/svelte/icons/mic-off';
import Play from '@lucide/svelte/icons/play';
import Pause from '@lucide/svelte/icons/pause';
import Trash2 from '@lucide/svelte/icons/trash-2';
import Phone from '@lucide/svelte/icons/phone';
import MonitorUp from '@lucide/svelte/icons/monitor-up';
import File from '@lucide/svelte/icons/file';
import Loader from '@lucide/svelte/icons/loader';
import Paperclip from '@lucide/svelte/icons/paperclip';
import Send from '@lucide/svelte/icons/send';
import WifiOff from '@lucide/svelte/icons/wifi-off';
import Wifi from '@lucide/svelte/icons/wifi';
import Network from '@lucide/svelte/icons/network';
import Radar from '@lucide/svelte/icons/radar';
import MessageSquare from '@lucide/svelte/icons/message-square';
import PhoneOff from '@lucide/svelte/icons/phone-off';
import Check from '@lucide/svelte/icons/check';
import CheckCheck from '@lucide/svelte/icons/check-check';
import Clock from '@lucide/svelte/icons/clock';
import CircleAlert from '@lucide/svelte/icons/circle-alert';
import RotateCw from '@lucide/svelte/icons/rotate-cw';
import Users from '@lucide/svelte/icons/users';
import UserPlus from '@lucide/svelte/icons/user-plus';
import UserMinus from '@lucide/svelte/icons/user-minus';
import Smile from '@lucide/svelte/icons/smile';
import Pencil from '@lucide/svelte/icons/pencil';
import Search from '@lucide/svelte/icons/search';
import Pin from '@lucide/svelte/icons/pin';
import PinOff from '@lucide/svelte/icons/pin-off';
import BellOff from '@lucide/svelte/icons/bell-off';
import Archive from '@lucide/svelte/icons/archive';
import GripHorizontal from '@lucide/svelte/icons/grip-horizontal';
import MoreHorizontal from '@lucide/svelte/icons/more-horizontal';
import Share2 from '@lucide/svelte/icons/share-2';
import SquarePen from '@lucide/svelte/icons/square-pen';
import Star from '@lucide/svelte/icons/star';
import Heart from '@lucide/svelte/icons/heart';
import Download from '@lucide/svelte/icons/download';
import KeyRound from '@lucide/svelte/icons/key-round';
import ShieldCheck from '@lucide/svelte/icons/shield-check';
import ShieldBan from '@lucide/svelte/icons/shield-ban';
import PaintBucket from '@lucide/svelte/icons/paint-bucket';
import Bell from '@lucide/svelte/icons/bell';
import BellRing from '@lucide/svelte/icons/bell-ring';
import CircleHelp from '@lucide/svelte/icons/circle-help';
import Store from '@lucide/svelte/icons/store';
import Compass from '@lucide/svelte/icons/compass';
import LayoutGrid from '@lucide/svelte/icons/layout-grid';
import Maximize from '@lucide/svelte/icons/maximize';
import Minimize from '@lucide/svelte/icons/minimize';
import Code from '@lucide/svelte/icons/code';
import Power from '@lucide/svelte/icons/power';
import Terminal from '@lucide/svelte/icons/terminal';
import Activity from '@lucide/svelte/icons/activity';
import ListPlus from '@lucide/svelte/icons/list-plus';
import Scale from '@lucide/svelte/icons/scale';
import Package from '@lucide/svelte/icons/package';
import Container from '@lucide/svelte/icons/container';
import NotebookPen from '@lucide/svelte/icons/notebook-pen';
import Forward from '@lucide/svelte/icons/forward';
import Mailbox from '@lucide/svelte/icons/mailbox';
import Wallet from '@lucide/svelte/icons/wallet';
import House from '@lucide/svelte/icons/house';
import Upload from '@lucide/svelte/icons/upload';
import Handshake from '@lucide/svelte/icons/handshake';
import QrCode from '@lucide/svelte/icons/qr-code';
import ListChecks from '@lucide/svelte/icons/list-checks';
import Inbox from '@lucide/svelte/icons/inbox';
import Folder from '@lucide/svelte/icons/folder';
import Tag from '@lucide/svelte/icons/tag';
import Eye from '@lucide/svelte/icons/eye';
import EyeOff from '@lucide/svelte/icons/eye-off';
import FolderPlus from '@lucide/svelte/icons/folder-plus';
import PanelLeft from '@lucide/svelte/icons/panel-left';
import CalendarCheck from '@lucide/svelte/icons/calendar-check';
// Footer items (ctx.window.setStatus) refer to icons by NAME through this registry.
import CircleX from '@lucide/svelte/icons/circle-x';
import CircleCheck from '@lucide/svelte/icons/circle-check';
import GitBranch from '@lucide/svelte/icons/git-branch';
import CircleEllipsis from '@lucide/svelte/icons/circle-ellipsis';
import ZoomIn from '@lucide/svelte/icons/zoom-in';
import ZoomOut from '@lucide/svelte/icons/zoom-out';

export const ICONS = {
    'circle-x': CircleX,
    'circle-check': CircleCheck,
    'git-branch': GitBranch,
    'circle-ellipsis': CircleEllipsis,
    database: Database,
    globe: Globe,
    puzzle: Puzzle,
    server: Server,
    'hard-drive': HardDrive,
    'memory-stick': MemoryStick,
    'app-window': AppWindow,
    settings: Settings,
    palette: Palette,
    bot: Bot,
    'dollar-sign': DollarSign,
    gauge: Gauge,
    history: History,
    brain: Brain,
    drama: Drama,
    plus: Plus,
    'chevron-down': ChevronDown,
    'chevron-right': ChevronRight,
    'chevron-left': ChevronLeft,
    'message-circle': MessageCircle,
    'sliders-horizontal': SlidersHorizontal,
    user: User,
    lock: Lock,
    copy: Copy,
    x: X,
    video: Video,
    'video-off': VideoOff,
    mic: Mic,
    'mic-off': MicOff,
    play: Play,
    pause: Pause,
    'trash-2': Trash2,
    phone: Phone,
    'monitor-up': MonitorUp,
    file: File,
    loader: Loader,
    paperclip: Paperclip,
    send: Send,
    'wifi-off': WifiOff,
    wifi: Wifi,
    network: Network,
    radar: Radar,
    'message-square': MessageSquare,
    'phone-off': PhoneOff,
    check: Check,
    'check-check': CheckCheck,
    clock: Clock,
    'circle-alert': CircleAlert,
    'rotate-cw': RotateCw,
    users: Users,
    'user-plus': UserPlus,
    'user-minus': UserMinus,
    smile: Smile,
    pencil: Pencil,
    search: Search,
    pin: Pin,
    'pin-off': PinOff,
    'bell-off': BellOff,
    archive: Archive,
    'grip-horizontal': GripHorizontal,
    'more-horizontal': MoreHorizontal,
    'share-2': Share2,
    'square-pen': SquarePen,
    star: Star,
    heart: Heart,
    download: Download,
    'key-round': KeyRound,
    'shield-check': ShieldCheck,
    'shield-ban': ShieldBan,
    'paint-bucket': PaintBucket,
    bell: Bell,
    'bell-ring': BellRing,
    'circle-help': CircleHelp,
    store: Store,
    compass: Compass,
    'layout-grid': LayoutGrid,
    maximize: Maximize,
    minimize: Minimize,
    'list-plus': ListPlus,
    scale: Scale,
    package: Package,
    container: Container,
    'notebook-pen': NotebookPen,
    forward: Forward,
    mailbox: Mailbox,
    wallet: Wallet,
    house: House,
    upload: Upload,
    handshake: Handshake,
    'qr-code': QrCode,
    'list-checks': ListChecks,
    inbox: Inbox,
    folder: Folder,
    tag: Tag,
    eye: Eye,
    'eye-off': EyeOff,
    'folder-plus': FolderPlus,
    'panel-left': PanelLeft,
    'calendar-check': CalendarCheck,
    // Used by the DCode manifest; missing here it silently fell back to AppWindow.
    code: Code,
    // Used by the "Claude Code connection" panel in the AiChat widget.
    power: Power,
    terminal: Terminal,
    activity: Activity,
    'zoom-in': ZoomIn,
    'zoom-out': ZoomOut,
};

export function resolveIcon(key) {
    return ICONS[key] ?? AppWindow;
}

const TINTS = {
    blue: 'var(--dlabsos-blue)',
    green: 'var(--dlabsos-green)',
    orange: 'var(--dlabsos-orange)',
    purple: 'var(--dlabsos-purple)',
    warn: 'var(--dlabsos-warn)',
    red: 'var(--dlabsos-danger)',
    gray: 'var(--dlabsos-status-muted)',
};

// Icon tile background for NavItem/Row: a semantic tint name, or any CSS color passed through.
export function tintColor(tint) {
    return TINTS[tint] ?? tint ?? TINTS.blue;
}
