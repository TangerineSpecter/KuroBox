export type DesktopViewKey =
  | "workspace"
  | "analytics"
  | "smartclean"
  | "albums"
  | "swipe";

export type CategoryKey =
  | "random"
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

export interface MediaAssetDto {
  id: number;
  sourceType: "local" | "photokit" | "demo";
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
  aestheticScore: number | null;
  blurScore: number | null;
  isUtility: boolean;
  utilityCategory: string | null;
  utilityReason: string | null;
  ocrSummary: string | null;
  thumbUrl: string;
  /** 仅演示数据时用于兜底色块/场景渲染 */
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
}

export interface LibraryOverview {
  hasRealData: boolean;
  totalCount: number;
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

export interface ScanSourceDto {
  id: number;
  sourceType: "local" | "photokit";
  pathOrId: string;
  displayName: string;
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
}

export interface AppSettings {
  scanUnreviewedOnly: boolean;
  largeVideoThresholdMb: number;
  safeDeleteToTrash: boolean;
  similarityLevel: SimilarityLevel;
  enableVisionAi: boolean;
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
}
