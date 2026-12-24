import presets from "./siglip.json";

export type DesktopViewKey =
  | "workspace"
  | "analytics"
  | "smartclean"
  | "albums"
  | "swipe"
  | "graph"
  | "culling"
  | "folders"
  | "people";

export type CategoryKey =
  | "smart_recommend"
  | "random"
  | "unreviewed"
  | "onthisday"
  | "week"
  | "month"
  | "year"
  | "duplicates"
  | "videos"
  | "screenshots"
  | "recordings"
  | "livephotos"
  | "largevideos"
  | "utility"
  | "all";

export type SimilarityLevel = "strict" | "standard" | "loose";

export const basicTagLabels = {
  colorable: "可上色", colorized: "上色成品", monochrome: "黑白", low_saturation: "低饱和度",
  partial_color: "局部彩色", color: "彩色",
  cat: "猫咪", dog: "狗狗", people: "人物", scenery: "风景", food: "美食", building: "建筑",
  game: "游戏", illustration: "插画", meme: "疑似表情包", shopping: "电商",
  chat: "聊天", payment: "支付", document: "文档", camera: "相机拍摄", phone: "手机拍摄", raw: "RAW"
} as const;

export type ContentTag = keyof typeof basicTagLabels | keyof typeof presets;
export const contentTagLabels: Record<ContentTag, string> = {
  ...basicTagLabels,
  ...Object.fromEntries(Object.entries(presets).map(([key, [label]]) => [key, label]))
} as Record<ContentTag, string>;

export interface SemanticStatus {
  enabled: boolean;
  installed: boolean;
  count: number;
  total: number;
}

export type SemanticGraphMode = "overview" | "topic" | "photo";

export interface GraphNodeDto {
  id: string;
  kind: "concept" | "photo";
  label: string;
  tagKey: string | null;
  assetId: number | null;
  count: number;
  totalBytes: number;
  hop: number;
  coverThumbUrl: string | null;
  asset: MediaAssetDto | null;
}

export interface GraphEdgeDto {
  source: string;
  target: string;
  kind: "concept_concept" | "concept_photo" | "photo_photo";
  weight: number;
  coCount: number;
}

export interface SemanticGraphDto {
  mode: SemanticGraphMode;
  focusId: string;
  focusLabel: string;
  vectorizedCount: number;
  totalImages: number;
  activeConcepts: number;
  nodes: GraphNodeDto[];
  edges: GraphEdgeDto[];
}

export interface MediaAssetDto {
  contentTags?: ContentTag[];
  id: number;
  sourceType: "local" | "photokit" | "demo";
  sourceRoot: string;
  externalId: string;
  filename: string;
  formatExt: string;
  mediaType: "image" | "video";
  isCloudOnly: boolean;
  fileSize: number;
  duration: number;
  takenAt: number;
  width: number;
  height: number;
  mediaSubtypes: number;
  scanStage: number;
  reviewed: boolean;
  keepCount?: number;
  cooldownUntil?: number | null;
  isLocked?: boolean;
  aestheticScore: number | null;
  blurScore: number | null;
  overallScore?: number | null;
  isUtility: boolean;
  utilityCategory: string | null;
  utilityReason: string | null;
  ocrSummary: string | null;
  thumbUrl: string;
  recommendScore?: number | null;
  recommendReasons?: string[];
  recommendMode?: "high_risk" | "boundary" | "explore";
  /** 仅浏览器纯预览演示数据时用于兜底渲染 */
  demoScene?: string;
  demoTitle?: string;
  demoColor?: string;
  demoTag?: string;
}

export interface TimeBucketStat {
  total: number;
  pending: number;
}

export interface UsageCategoryStat {
  id: string;
  title: string;
  desc: string;
  count: number;
  sizeBytes: number;
  mediaType: "image" | "video";
}

export interface FormatBreakdownItem {
  id: string;
  label: string;
  sizeBytes: number;
  count: number;
  percent: number;
}

export interface YearCountItem {
  year: number;
  count: number;
}

export interface MonthCountItem {
  month: number;
  count: number;
  sizeBytes?: number;
}

export interface YearlyMonthlyItem {
  year: number;
  total: number;
  totalBytes?: number;
  months: MonthCountItem[];
}

export interface ScoreBucketItem {
  min: number;
  max: number;
  label: string;
  count: number;
}

export interface TagStatItem {
  tag: string;
  count: number;
  sizeBytes: number;
}

export interface DayCountItem {
  date: string;
  count: number;
}

export interface YearlyHeatmapItem {
  year: number;
  total: number;
  days: DayCountItem[];
}

export interface OrientationStats {
  landscapeCount: number;
  portraitCount: number;
  squareCount: number;
}

export interface DeviceStats {
  phoneCount: number;
  cameraCount: number;
  rawCount: number;
}

export interface LibraryInsights {
  spanYears: number;
  spanMonths: number;
  spanRange: string;
  peakYear: number;
  peakYearCount: number;
  peakMonth: string;
  peakMonthCount: number;
  peakDay: string;
  peakDayCount: number;
  avgPerMonth: number;
  activeMonths: number;
  yearlyDistribution: YearCountItem[];
  peakYearMonthly: MonthCountItem[];
  monthlyByYear: YearlyMonthlyItem[];
  scoreDistribution: ScoreBucketItem[];
  visionScoredCount: number;
  totalScoredCount: number;
  avgScore: number;
  cleanedCount: number;
  videoTotalDurationSecs: number;
  favoriteCount: number;
  burstCount: number;
  orientation: OrientationStats;
  device: DeviceStats;
  hourlyDistribution: number[];
  weekdayDistribution: number[];
  topTags: TagStatItem[];
  dailyHeatmapByYear: YearlyHeatmapItem[];
  largestAssets: MediaAssetDto[];
}

export interface LibraryOverview {
  hasRealData: boolean;
  totalCount: number;
  unreviewedTotal: number;
  totalBytes: number;
  localBytes: number;
  cloudBytes: number;
  photosCount: number;
  photosBytes: number;
  videosCount: number;
  videosBytes: number;
  onThisDayCount: number;
  duplicatesCount: number;
  duplicatesBytes: number;
  similarGroupsCount: number;
  utilityCount: number;
  utilityBytes: number;
  screenshotsCount: number;
  screenshotsBytes: number;
  recordingsCount: number;
  recordingsBytes: number;
  livePhotosCount: number;
  livePhotosBytes: number;
  largeVideosCount: number;
  largeVideosBytes: number;
  weekBucket: TimeBucketStat;
  monthBucket: TimeBucketStat;
  yearBucket: TimeBucketStat;
  usageItems: UsageCategoryStat[];
  formatBreakdown: FormatBreakdownItem[];
  insights: LibraryInsights;
  freedTotalBytes: number;
}

export interface GroupMemberDto {
  asset: MediaAssetDto;
  bestScore: number;
  isRecommended: boolean;
  reasonTags: string[];
}

export interface AssetGroupDto {
  groupId: number;
  groupType: "exact" | "cloud_dup" | "similar" | "burst" | "raw_pair";
  reclaimableBytes: number;
  members: GroupMemberDto[];
}

export type ScanSourceRole = "daily" | "studio";

export interface ScanSourceDto {
  id: number;
  sourceType: "local" | "photokit";
  pathOrId: string;
  displayName: string;
  sourceRole?: ScanSourceRole;
  lastScannedAt: number | null;
  assetCount: number;
}

export interface ScanProgress {
  isRunning: boolean;
  stage: number;
  stageLabel: string;
  sourceName: string;
  processed: number;
  total: number;
  duplicatesFound: number;
  similarGroupsFound: number;
  lastError: string | null;
}

export interface CleanupResult {
  deletedCount: number;
  freedLocalBytes: number;
  freedCloudBytes: number;
  failedIds: number[];
  cancelled?: boolean;
}

export interface CleanupLogDto {
  id: number;
  externalId: string;
  filename: string;
  sourceType: string;
  fileSize: number;
  isCloudOnly: boolean;
  category: string;
  cleanedAt: number;
}

export interface AssetQueryFilter {
  contentTags?: ContentTag[];
  category?: string;
  sourceRoot?: string;
  mediaType?: "all" | "image" | "video" | "screenshot";
  onlyUnreviewed?: boolean;
  search?: string;
  sortBy?: "date_desc" | "size_desc" | "score_desc" | "random";
  limit?: number;
  offset?: number;
  largeVideoThresholdMb?: number;
  scoreMin?: number;
  scoreMax?: number;
  takenStart?: number;
  takenEnd?: number;
  takenHour?: number;
  takenWeekday?: number;
}

export interface AssetPageDto {
  items: MediaAssetDto[];
  totalCount: number;
}


export interface PhotoKitAlbumDto {
  coverUrls: string[];
  canDelete: boolean;
  localId: string;
  title: string;
  assetCount: number;
}

export type AppIconKey =
  | "polaroid-mist"
  | "polaroid-ivory"
  | "polaroid-gold"
  | "viewfinder-paper";

export type AppIconBackdropKey =
  | "apricot"
  | "cerulean"
  | "rose"
  | "celadon"
  | "buttercream"
  | "lavender"
  | "porcelain"
  | "sunset";

export interface AppSettings {
  scanUnreviewedOnly: boolean;
  largeVideoThresholdMb: number;
  safeDeleteToTrash: boolean;
  similarityLevel: SimilarityLevel;
  enableVisionAi: boolean;
  originalPolicy: "manual" | "view" | "zoom" | "offline";
  studioCacheMb: number;
  studioDays: number;
  appIcon: AppIconKey;
  appIconBackdrop: AppIconBackdropKey;
  searchShortcut: string;
}

export interface BridgeCapabilities {
  bridgeVersion: string;
  osVersion: string;
  supportsAestheticsV15: boolean;
  supportsFoundationModels: boolean;
  photoKitAuthStatus: number;
}

export interface SystemCapabilities {
  bridge: BridgeCapabilities;
  thumbCacheDir: string;
  arch: string;
  os: string;
  supportsSystemPhotos?: boolean;
  supportsLivePhotoSlim?: boolean;
  supportsCloudThumbnails?: boolean;
  supportsDynamicIcon?: boolean;
  aiBackend?: string;
}

export interface PreferenceModelStatsDto {
  stage: string;
  sampleKeep: number;
  sampleDelete: number;
  totalSamples: number;
  lockedCount: number;
  coolingCount: number;
  topDeleteSignals: string[];
  topKeepSignals: string[];
  updatedAt: number;
}

export type SearchMode = "hybrid" | "ocr" | "semantic";

export interface SearchRequest {
  query: string;
  mode?: SearchMode;
  limit?: number;
  mediaType?: "all" | "image" | "video" | "screenshot";
  sourceRoot?: string;
}

export interface SearchHitDto {
  asset: MediaAssetDto;
  score: number;
  matchSource: "ocr" | "semantic" | "tag" | "filename" | "hybrid" | "filter";
  matchedSources: string[];
  ocrSnippet: string | null;
  semanticSimilarity: number | null;
}

export interface SearchResponseDto {
  query: string;
  mode: SearchMode;
  hits: SearchHitDto[];
  total: number;
  elapsedMs: number;
  parsedFilters: string[];
  semanticAvailable: boolean;
  semanticUsed: boolean;
  ocrIndexedCount: number;
  ocrTotalImages: number;
}

export interface OcrIndexStatusDto {
  totalImages: number;
  indexedCount: number;
  withTextCount: number;
  pendingLocalCount: number;
}

export interface AssetOcrTextDto {
  assetId: number;
  text: string | null;
  status: number;
  freshlyRecognized: boolean;
}

export interface TextModelStatusDto {
  installed: boolean;
  imageIndexReady: boolean;
  imageIndexedCount: number;
  vocabSize: number;
  releaseUrl: string;
}

export interface OcrModelStatusDto {
  required: boolean;
  installed: boolean;
  releaseUrl: string;
}

export type PhotoThemeKey =
  | "portrait"
  | "landscape"
  | "animal"
  | "night"
  | "food"
  | "general";

export interface FolderNodeDto {
  sourceId: number;
  sourceType: "local" | "photokit";
  sourceRole: ScanSourceRole;
  sourceName: string;
  sourceRoot: string;
  relDir: string;
  displayName: string;
  isSourceRoot: boolean;
  totalCount: number;
  imageCount: number;
  rawCount: number;
  totalBytes: number;
  culledCount: number;
  star5Count: number;
  star4Count: number;
  rejectCount: number;
  latestTakenAt: number;
  coverThumbUrl: string | null;
}

export interface CullingScope {
  sourceRoot: string | null;
  relDir: string | null;
  displayName: string;
}

export interface CullingAssetDto {
  id: number;
  sourceType: "local" | "photokit" | "demo";
  sourceRoot: string;
  relDir: string;
  externalId: string;
  filename: string;
  formatExt: string;
  fileSize: number;
  takenAt: number;
  width: number;
  height: number;
  isRaw: boolean;
  isCloudOnly: boolean;
  contentId: string | null;
  thumbUrl: string;
  hdThumbUrl: string;
  photoTheme: PhotoThemeKey;
  aiRating: number | null;
  userRating: number | null;
  effectiveRating: number;
  pickFlag: number;
  qualityScore: number | null;
  subjectSharpness: number | null;
  globalSharpness: number | null;
  highlightClipPct: number | null;
  shadowClipPct: number | null;
  reasons: string[];
  hasFace: boolean;
  hasClosedEye: boolean;
  hasSmile: boolean;
  xmpSyncedAt: number | null;
  contentTags: string[];
}

export interface CullingSummaryDto {
  totalCount: number;
  rawCount: number;
  culledCount: number;
  picksCount: number;
  rejectsCount: number;
  rejectBytes: number;
  star5Count: number;
  star4Count: number;
  star3Count: number;
  star2Count: number;
  star1Count: number;
  unratedCount: number;
  portraitCount: number;
  landscapeCount: number;
  animalCount: number;
  nightCount: number;
  otherThemeCount: number;
}

export interface CullingPageDto {
  items: CullingAssetDto[];
  totalCount: number;
  summary: CullingSummaryDto;
}

export interface CullingQueryFilter {
  sourceRoot?: string | null;
  relDir?: string | null;
  includeSubfolders?: boolean;
  filterMode?: "all" | "picks" | "rejects" | "star5" | "star4plus" | "star3plus" | "unrated";
  theme?: "all" | PhotoThemeKey;
  onlyRaw?: boolean;
  sortBy?: "date_desc" | "date_asc" | "rating_desc" | "sharpness_desc" | "filename_asc";
  limit?: number;
  offset?: number;
}

export interface CullingRunRequest {
  sourceRoot?: string | null;
  relDir?: string | null;
  includeSubfolders?: boolean;
  themePreset?: "auto" | PhotoThemeKey;
  onlyUnrated?: boolean;
  limit?: number;
}

export interface CullingRunResult {
  processedCount: number;
  star5Count: number;
  star4Count: number;
  rejectCount: number;
  skippedCloudCount: number;
  elapsedMs: number;
}

export interface XmpExportRequest {
  sourceRoot?: string | null;
  relDir?: string | null;
  includeSubfolders?: boolean;
  assetIds?: number[];
  minRating?: number;
  includeRejects?: boolean;
}

export interface XmpExportResult {
  exportedCount: number;
  skippedCount: number;
  failedCount: number;
}

export interface RejectCleanupRequest {
  sourceRoot?: string | null;
  relDir?: string | null;
  includeSubfolders?: boolean;
  assetIds?: number[];
  includeRawJpgPairs: boolean;
}

export interface RejectCleanupResult {
  deletedCount: number;
  pairedExtraCount: number;
  freedBytes: number;
  failedIds: number[];
}

export interface PersonDto {
  id: number;
  name: string;
  photoCount: number;
  star4plusCount: number;
  coverThumbUrl: string | null;
  updatedAt: number;
}

export interface PortraitOverviewDto {
  totalPortraitCount: number;
  rawPortraitCount: number;
  star4plusPortraitCount: number;
  closedEyeCount: number;
  persons: PersonDto[];
  recentPortraits: CullingAssetDto[];
}
