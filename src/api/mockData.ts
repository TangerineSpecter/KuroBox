import type {
  AssetGroupDto,
  CategoryKey,
  LibraryOverview,
  MediaAssetDto
} from "@/types/media";
import { buildDemoSceneSvgDataUri } from "@/utils/format";

const MB = 1024 * 1024;

export function createEmptyOverview(largeVideoThresholdMb = 300): LibraryOverview {
  return {
    hasRealData: false,
    totalCount: 0,
    unreviewedTotal: 0,
    totalBytes: 0,
    localBytes: 0,
    cloudBytes: 0,
    photosCount: 0,
    photosBytes: 0,
    videosCount: 0,
    videosBytes: 0,
    onThisDayCount: 0,
    duplicatesCount: 0,
    duplicatesBytes: 0,
    similarGroupsCount: 0,
    utilityCount: 0,
    utilityBytes: 0,
    screenshotsCount: 0,
    screenshotsBytes: 0,
    recordingsCount: 0,
    recordingsBytes: 0,
    livePhotosCount: 0,
    livePhotosBytes: 0,
    largeVideosCount: 0,
    largeVideosBytes: 0,
    weekBucket: { total: 0, pending: 0 },
    monthBucket: { total: 0, pending: 0 },
    yearBucket: { total: 0, pending: 0 },
    usageItems: [
      {
        id: "screenshots",
        title: "截图",
        desc: "系统截图",
        count: 0,
        sizeBytes: 0,
        mediaType: "image"
      },
      {
        id: "livephotos",
        title: "Live Photos",
        desc: "包含动态片段",
        count: 0,
        sizeBytes: 0,
        mediaType: "image"
      },
      {
        id: "largevideos",
        title: "大视频",
        desc: `单项超过 ${largeVideoThresholdMb} MB`,
        count: 0,
        sizeBytes: 0,
        mediaType: "video"
      }
    ],
    formatBreakdown: [
      { id: "video", label: "MOV / MP4 视频", sizeBytes: 0, count: 0, percent: 0 },
      { id: "heic", label: "HEIC / HEIF 高效照片", sizeBytes: 0, count: 0, percent: 0 },
      { id: "png", label: "PNG 截图与无损图片", sizeBytes: 0, count: 0, percent: 0 },
      { id: "other", label: "JPG / RAW 与其他照片", sizeBytes: 0, count: 0, percent: 0 }
    ],
    insights: {
      spanYears: 0,
      spanMonths: 0,
      spanRange: "—",
      peakYear: 0,
      peakYearCount: 0,
      peakMonth: "—",
      peakMonthCount: 0,
      peakDay: "—",
      peakDayCount: 0,
      avgPerMonth: 0,
      activeMonths: 0,
      yearlyDistribution: [],
      peakYearMonthly: Array.from({ length: 12 }, (_, idx) => ({
        month: idx + 1,
        count: 0,
        sizeBytes: 0
      })),
      monthlyByYear: [],
      scoreDistribution: Array.from({ length: 10 }, (_, idx) => ({
        min: idx * 10,
        max: (idx + 1) * 10,
        label: `${idx * 10}~${(idx + 1) * 10}`,
        count: 0
      })),
      visionScoredCount: 0,
      totalScoredCount: 0,
      avgScore: 0,
      cleanedCount: 0,
      videoTotalDurationSecs: 0,
      favoriteCount: 0,
      burstCount: 0,
      orientation: { landscapeCount: 0, portraitCount: 0, squareCount: 0 },
      device: { phoneCount: 0, cameraCount: 0, rawCount: 0 },
      hourlyDistribution: Array.from({ length: 24 }, () => 0),
      weekdayDistribution: Array.from({ length: 7 }, () => 0),
      topTags: [],
      dailyHeatmapByYear: [],
      largestAssets: []
    },
    freedTotalBytes: 0
  };
}

function demoAsset(
  id: number,
  filename: string,
  sizeMB: number,
  mediaType: "image" | "video",
  scene: string,
  title: string,
  color: string,
  tag: string,
  extra?: Partial<MediaAssetDto>
): MediaAssetDto {
  const ext = filename.split(".").pop()?.toLowerCase() || "heic";
  return {
    id,
    sourceType: "demo",
    sourceRoot: "/Users/demo/Pictures",
    externalId: `/Users/demo/Pictures/${filename}`,
    filename,
    formatExt: ext,
    mediaType,
    isCloudOnly: false,
    fileSize: Math.round(sizeMB * MB),
    duration: mediaType === "video" ? 32 : 0,
    takenAt:
      Math.floor(new Date("2025-12-31T17:23:00+08:00").getTime() / 1000) -
      id * 86400,
    width: 4032,
    height: 3024,
    mediaSubtypes: 0,
    scanStage: 3,
    reviewed: false,
    aestheticScore: 0.72,
    blurScore: 84,
    overallScore: Number((62 + ((id * 13) % 34) + 0.4).toFixed(1)),
    isUtility: false,
    utilityCategory: null,
    utilityReason: null,
    ocrSummary: null,
    contentTags: mediaType === "video" ? [] :
      scene === "cat" ? ["cat", "phone"] :
      scene === "mountain" || scene === "sunset" ? ["scenery", "camera"] :
      scene === "coffee" ? ["food"] : scene === "park" ? ["dog"] :
      title.includes("订单") ? ["shopping"] : title.includes("账单") ? ["payment"] :
      scene === "shot" ? ["document"] : [],
    thumbUrl: buildDemoSceneSvgDataUri(scene, title),
    demoScene: scene,
    demoTitle: title,
    demoColor: color,
    demoTag: tag,
    ...extra
  };
}

export function createDemoOverview(): LibraryOverview {
  return {
    hasRealData: false,
    totalCount: 259,
    unreviewedTotal: 259,
    totalBytes: Math.round(861 * MB),
    localBytes: Math.round(861 * MB),
    cloudBytes: 0,
    photosCount: 209,
    photosBytes: Math.round(273 * MB),
    videosCount: 50,
    videosBytes: Math.round(588 * MB),
    onThisDayCount: 1,
    duplicatesCount: 3,
    duplicatesBytes: Math.round(11.1 * MB),
    similarGroupsCount: 3,
    utilityCount: 6,
    utilityBytes: Math.round(15.5 * MB),
    screenshotsCount: 21,
    screenshotsBytes: Math.round(62.6 * MB),
    recordingsCount: 2,
    recordingsBytes: Math.round(50.6 * MB),
    livePhotosCount: 1,
    livePhotosBytes: Math.round(5.3 * MB),
    largeVideosCount: 0,
    largeVideosBytes: 0,
    weekBucket: { total: 7, pending: 7 },
    monthBucket: { total: 17, pending: 17 },
    yearBucket: { total: 36, pending: 36 },
    usageItems: [
      {
        id: "screenshots",
        title: "截图",
        desc: "系统截图",
        count: 21,
        sizeBytes: Math.round(62.6 * MB),
        mediaType: "image"
      },
      {
        id: "livephotos",
        title: "Live Photos",
        desc: "包含动态片段",
        count: 1,
        sizeBytes: Math.round(5.3 * MB),
        mediaType: "image"
      },
      {
        id: "largevideos",
        title: "大视频",
        desc: "单项超过 300 MB",
        count: 0,
        sizeBytes: 0,
        mediaType: "video"
      }
    ],
    formatBreakdown: [
      {
        id: "video",
        label: "MOV / MP4 视频（4K · 1080p）",
        sizeBytes: Math.round(588 * MB),
        count: 50,
        percent: 68
      },
      {
        id: "heic",
        label: "HEIC 高效照片",
        sizeBytes: Math.round(202 * MB),
        count: 178,
        percent: 24
      },
      {
        id: "png",
        label: "PNG 截图与无损图片",
        sizeBytes: Math.round(71 * MB),
        count: 31,
        percent: 8
      }
    ],
    insights: {
      spanYears: 5,
      spanMonths: 6,
      spanRange: "2021 — 2026",
      peakYear: 2025,
      peakYearCount: 83,
      peakMonth: "2025.12",
      peakMonthCount: 22,
      peakDay: "2025.12.31",
      peakDayCount: 22,
      avgPerMonth: 6,
      activeMonths: 46,
      yearlyDistribution: [
        { year: 2021, count: 23 },
        { year: 2022, count: 36 },
        { year: 2023, count: 46 },
        { year: 2024, count: 56 },
        { year: 2025, count: 83 },
        { year: 2026, count: 36 }
      ],
      peakYearMonthly: [
        { month: 1, count: 4, sizeBytes: Math.round(14.2 * MB) },
        { month: 2, count: 3, sizeBytes: Math.round(9.8 * MB) },
        { month: 3, count: 5, sizeBytes: Math.round(18.4 * MB) },
        { month: 4, count: 6, sizeBytes: Math.round(21.0 * MB) },
        { month: 5, count: 8, sizeBytes: Math.round(29.5 * MB) },
        { month: 6, count: 4, sizeBytes: Math.round(15.2 * MB) },
        { month: 7, count: 7, sizeBytes: Math.round(24.6 * MB) },
        { month: 8, count: 9, sizeBytes: Math.round(33.1 * MB) },
        { month: 9, count: 4, sizeBytes: Math.round(14.0 * MB) },
        { month: 10, count: 6, sizeBytes: Math.round(22.4 * MB) },
        { month: 11, count: 5, sizeBytes: Math.round(19.1 * MB) },
        { month: 12, count: 22, sizeBytes: Math.round(94.8 * MB) }
      ],
      monthlyByYear: [
        {
          year: 2026,
          total: 36,
          totalBytes: Math.round(148 * MB),
          months: [
            { month: 1, count: 3, sizeBytes: Math.round(11.4 * MB) },
            { month: 2, count: 2, sizeBytes: Math.round(8.2 * MB) },
            { month: 3, count: 4, sizeBytes: Math.round(16.1 * MB) },
            { month: 4, count: 5, sizeBytes: Math.round(19.5 * MB) },
            { month: 5, count: 6, sizeBytes: Math.round(25.2 * MB) },
            { month: 6, count: 3, sizeBytes: Math.round(11.0 * MB) },
            { month: 7, count: 2, sizeBytes: Math.round(8.8 * MB) },
            { month: 8, count: 3, sizeBytes: Math.round(13.4 * MB) },
            { month: 9, count: 2, sizeBytes: Math.round(7.6 * MB) },
            { month: 10, count: 3, sizeBytes: Math.round(12.2 * MB) },
            { month: 11, count: 2, sizeBytes: Math.round(9.4 * MB) },
            { month: 12, count: 1, sizeBytes: Math.round(5.2 * MB) }
          ]
        },
        {
          year: 2025,
          total: 83,
          totalBytes: Math.round(316 * MB),
          months: [
            { month: 1, count: 4, sizeBytes: Math.round(14.2 * MB) },
            { month: 2, count: 3, sizeBytes: Math.round(9.8 * MB) },
            { month: 3, count: 5, sizeBytes: Math.round(18.4 * MB) },
            { month: 4, count: 6, sizeBytes: Math.round(21.0 * MB) },
            { month: 5, count: 8, sizeBytes: Math.round(29.5 * MB) },
            { month: 6, count: 4, sizeBytes: Math.round(15.2 * MB) },
            { month: 7, count: 7, sizeBytes: Math.round(24.6 * MB) },
            { month: 8, count: 9, sizeBytes: Math.round(33.1 * MB) },
            { month: 9, count: 4, sizeBytes: Math.round(14.0 * MB) },
            { month: 10, count: 6, sizeBytes: Math.round(22.4 * MB) },
            { month: 11, count: 5, sizeBytes: Math.round(19.1 * MB) },
            { month: 12, count: 22, sizeBytes: Math.round(94.8 * MB) }
          ]
        },
        {
          year: 2024,
          total: 56,
          totalBytes: Math.round(192 * MB),
          months: [
            { month: 1, count: 3, sizeBytes: Math.round(9.5 * MB) },
            { month: 2, count: 4, sizeBytes: Math.round(13.2 * MB) },
            { month: 3, count: 5, sizeBytes: Math.round(17.1 * MB) },
            { month: 4, count: 4, sizeBytes: Math.round(13.8 * MB) },
            { month: 5, count: 9, sizeBytes: Math.round(32.0 * MB) },
            { month: 6, count: 3, sizeBytes: Math.round(10.2 * MB) },
            { month: 7, count: 6, sizeBytes: Math.round(21.4 * MB) },
            { month: 8, count: 5, sizeBytes: Math.round(17.6 * MB) },
            { month: 9, count: 4, sizeBytes: Math.round(13.5 * MB) },
            { month: 10, count: 7, sizeBytes: Math.round(24.2 * MB) },
            { month: 11, count: 3, sizeBytes: Math.round(9.8 * MB) },
            { month: 12, count: 3, sizeBytes: Math.round(9.7 * MB) }
          ]
        },
        {
          year: 2023,
          total: 46,
          totalBytes: Math.round(118 * MB),
          months: [
            { month: 1, count: 2, sizeBytes: Math.round(5.1 * MB) },
            { month: 2, count: 3, sizeBytes: Math.round(7.4 * MB) },
            { month: 3, count: 3, sizeBytes: Math.round(7.8 * MB) },
            { month: 4, count: 4, sizeBytes: Math.round(10.2 * MB) },
            { month: 5, count: 5, sizeBytes: Math.round(12.8 * MB) },
            { month: 6, count: 3, sizeBytes: Math.round(7.6 * MB) },
            { month: 7, count: 4, sizeBytes: Math.round(10.5 * MB) },
            { month: 8, count: 3, sizeBytes: Math.round(7.9 * MB) },
            { month: 9, count: 10, sizeBytes: Math.round(26.4 * MB) },
            { month: 10, count: 4, sizeBytes: Math.round(10.1 * MB) },
            { month: 11, count: 3, sizeBytes: Math.round(7.2 * MB) },
            { month: 12, count: 2, sizeBytes: Math.round(5.0 * MB) }
          ]
        },
        {
          year: 2022,
          total: 36,
          totalBytes: Math.round(58 * MB),
          months: [
            { month: 1, count: 2, sizeBytes: Math.round(3.1 * MB) },
            { month: 2, count: 2, sizeBytes: Math.round(3.2 * MB) },
            { month: 3, count: 3, sizeBytes: Math.round(4.8 * MB) },
            { month: 4, count: 3, sizeBytes: Math.round(4.9 * MB) },
            { month: 5, count: 4, sizeBytes: Math.round(6.4 * MB) },
            { month: 6, count: 2, sizeBytes: Math.round(3.3 * MB) },
            { month: 7, count: 5, sizeBytes: Math.round(8.1 * MB) },
            { month: 8, count: 6, sizeBytes: Math.round(9.7 * MB) },
            { month: 9, count: 3, sizeBytes: Math.round(4.8 * MB) },
            { month: 10, count: 2, sizeBytes: Math.round(3.2 * MB) },
            { month: 11, count: 2, sizeBytes: Math.round(3.2 * MB) },
            { month: 12, count: 2, sizeBytes: Math.round(3.3 * MB) }
          ]
        },
        {
          year: 2021,
          total: 23,
          totalBytes: Math.round(29 * MB),
          months: [
            { month: 1, count: 1, sizeBytes: Math.round(1.2 * MB) },
            { month: 2, count: 1, sizeBytes: Math.round(1.3 * MB) },
            { month: 3, count: 2, sizeBytes: Math.round(2.5 * MB) },
            { month: 4, count: 2, sizeBytes: Math.round(2.4 * MB) },
            { month: 5, count: 2, sizeBytes: Math.round(2.6 * MB) },
            { month: 6, count: 1, sizeBytes: Math.round(1.3 * MB) },
            { month: 7, count: 2, sizeBytes: Math.round(2.5 * MB) },
            { month: 8, count: 3, sizeBytes: Math.round(3.8 * MB) },
            { month: 9, count: 2, sizeBytes: Math.round(2.5 * MB) },
            { month: 10, count: 4, sizeBytes: Math.round(5.1 * MB) },
            { month: 11, count: 2, sizeBytes: Math.round(2.5 * MB) },
            { month: 12, count: 1, sizeBytes: Math.round(1.3 * MB) }
          ]
        }
      ],
      scoreDistribution: [
        { min: 0, max: 10, label: "0~10", count: 2 },
        { min: 10, max: 20, label: "10~20", count: 4 },
        { min: 20, max: 30, label: "20~30", count: 7 },
        { min: 30, max: 40, label: "30~40", count: 12 },
        { min: 40, max: 50, label: "40~50", count: 18 },
        { min: 50, max: 60, label: "50~60", count: 29 },
        { min: 60, max: 70, label: "60~70", count: 44 },
        { min: 70, max: 80, label: "70~80", count: 51 },
        { min: 80, max: 90, label: "80~90", count: 31 },
        { min: 90, max: 100, label: "90~100", count: 11 }
      ],
      visionScoredCount: 209,
      totalScoredCount: 209,
      avgScore: 69.4,
      cleanedCount: 14,
      videoTotalDurationSecs: 2485,
      favoriteCount: 24,
      burstCount: 9,
      orientation: {
        landscapeCount: 142,
        portraitCount: 98,
        squareCount: 19
      },
      device: {
        phoneCount: 176,
        cameraCount: 33,
        rawCount: 12
      },
      hourlyDistribution: [
        2, 1, 0, 0, 0, 1, 4, 9, 12, 15, 18, 21,
        19, 14, 16, 22, 28, 31, 19, 11, 7, 5, 3, 1
      ],
      weekdayDistribution: [24, 21, 26, 28, 34, 68, 58],
      topTags: [
        { tag: "scenery", count: 68, sizeBytes: Math.round(112 * MB) },
        { tag: "cat", count: 44, sizeBytes: Math.round(74 * MB) },
        { tag: "food", count: 36, sizeBytes: Math.round(52 * MB) },
        { tag: "people", count: 28, sizeBytes: Math.round(48 * MB) },
        { tag: "document", count: 21, sizeBytes: Math.round(31 * MB) },
        { tag: "building", count: 17, sizeBytes: Math.round(29 * MB) },
        { tag: "shopping", count: 11, sizeBytes: Math.round(16 * MB) },
        { tag: "dog", count: 8, sizeBytes: Math.round(14 * MB) }
      ],
      dailyHeatmapByYear: [
        {
          year: 2026,
          total: 36,
          days: [
            { date: "2026-01-12", count: 3 },
            { date: "2026-02-14", count: 2 },
            { date: "2026-03-09", count: 4 },
            { date: "2026-04-18", count: 5 },
            { date: "2026-05-02", count: 6 },
            { date: "2026-06-21", count: 3 },
            { date: "2026-07-15", count: 2 },
            { date: "2026-08-08", count: 3 },
            { date: "2026-09-20", count: 2 },
            { date: "2026-10-04", count: 3 },
            { date: "2026-11-11", count: 2 },
            { date: "2026-12-03", count: 1 }
          ]
        },
        {
          year: 2025,
          total: 83,
          days: [
            { date: "2025-01-19", count: 4 },
            { date: "2025-02-08", count: 3 },
            { date: "2025-03-22", count: 5 },
            { date: "2025-04-11", count: 6 },
            { date: "2025-05-03", count: 8 },
            { date: "2025-06-14", count: 4 },
            { date: "2025-07-26", count: 7 },
            { date: "2025-08-16", count: 9 },
            { date: "2025-09-24", count: 4 },
            { date: "2025-10-05", count: 6 },
            { date: "2025-11-18", count: 5 },
            { date: "2025-12-31", count: 22 }
          ]
        },
        {
          year: 2024,
          total: 56,
          days: [
            { date: "2024-01-06", count: 3 },
            { date: "2024-02-17", count: 4 },
            { date: "2024-03-24", count: 5 },
            { date: "2024-04-13", count: 4 },
            { date: "2024-05-04", count: 9 },
            { date: "2024-06-09", count: 3 },
            { date: "2024-07-20", count: 6 },
            { date: "2024-08-11", count: 5 },
            { date: "2024-09-15", count: 4 },
            { date: "2024-10-03", count: 7 },
            { date: "2024-11-23", count: 3 },
            { date: "2024-12-28", count: 3 }
          ]
        }
      ],
      largestAssets: [
        demoAsset(701, "MOV_0982.MOV", 112.0, "video", "night", "4K 60fps · 01:26", "#2D2A24", "视频", { duration: 86 }),
        demoAsset(501, "MOV_0815.MOV", 68.4, "video", "mountain", "露营延时 · 01:34", "#3A546B", "视频", { duration: 94 }),
        demoAsset(702, "MOV_0930.MOV", 46.5, "video", "mountain", "1080p · 00:54", "#485C6E", "视频", { duration: 54 }),
        demoAsset(403, "MOV_1021.MOV", 42.0, "video", "night", "街头吉他 · 01:08", "#3A3730", "视频", { duration: 68 }),
        demoAsset(901, "RPReplay_Final1765.MP4", 34.2, "video", "night", "屏幕录制 · 00:48", "#3C5D7A", "录屏", { duration: 48, mediaSubtypes: 32 })
      ]
    },
    freedTotalBytes: Math.round(48.6 * MB)
  };
}

export function createDemoCategoryMap(): Record<CategoryKey, MediaAssetDto[]> {
  const swipeDeck: MediaAssetDto[] = [
    demoAsset(101, "IMG_5128.HEIC", 6.9, "image", "sunset", "冬日海边落日", "#C87B5A", "照片"),
    demoAsset(102, "IMG_5104.HEIC", 4.2, "image", "cat", "午后小憩的猫", "#A98E6D", "照片"),
    demoAsset(103, "Screenshot_1220.PNG", 2.8, "image", "shot", "行程备忘截图", "#B8A889", "截图", {
      mediaSubtypes: 2,
      isUtility: true,
      utilityCategory: "expired_voucher",
      utilityReason: "命中过期凭证关键词「取件码」（已超过 45 天）",
      ocrSummary: "驿站取件码 4-2-1088"
    }),
    demoAsset(104, "IMG_4982.HEIC", 5.4, "image", "mountain", "清晨雪山湖泊", "#4E6D86", "照片"),
    demoAsset(105, "MOV_1044.MOV", 18.5, "video", "night", "街角霓虹夜市", "#242129", "视频", {
      duration: 19
    }),
    demoAsset(106, "IMG_4899.HEIC", 3.7, "image", "coffee", "手冲咖啡与可颂", "#C99864", "照片"),
    demoAsset(107, "IMG_4812.HEIC", 4.8, "image", "park", "草坪上的毛孩子", "#7E9B69", "照片"),
    demoAsset(108, "IMG_4765 (副本).PNG", 3.1, "image", "dup", "重复保存的账单", "#A95140", "重复", {
      isUtility: true,
      utilityCategory: "document",
      utilityReason: "疑似文档/账单截图（默认不勾选，请人工确认）"
    })
  ];

  return {
    all: swipeDeck,
    smart_recommend: swipeDeck.map((item, idx) => ({
      ...item,
      recommendScore: idx % 3 === 0 ? 0.84 : idx % 3 === 1 ? 0.52 : 0.24,
      recommendMode: idx % 3 === 0 ? "high_risk" : idx % 3 === 1 ? "boundary" : "explore",
      recommendReasons:
        idx % 3 === 0
          ? [item.isUtility ? "系统截图" : "观感评分偏低"]
          : idx % 3 === 1
            ? ["犹豫项 · 画面偏糊"]
            : ["随机探索"]
    })),
    unreviewed: swipeDeck,
    random: swipeDeck.slice(0, 6),
    onthisday: [
      demoAsset(201, "IMG_2023_1216.HEIC", 4.2, "image", "sunset", "2023年往年今日", "#C48A47", "回忆")
    ],
    week: [
      demoAsset(301, "IMG_5101.PNG", 2.4, "image", "shot", "聊天记录截图", "#C9A654", "截图", { mediaSubtypes: 2 }),
      demoAsset(302, "IMG_5104.HEIC", 3.8, "image", "coffee", "咖啡店随拍", "#8C6B4F", "照片"),
      demoAsset(303, "MOV_1044.MOV", 18.5, "video", "cat", "猫咪钻纸箱 00:19", "#2D2A24", "视频", { duration: 19 })
    ],
    month: [
      demoAsset(401, "IMG_4988.HEIC", 4.1, "image", "sunset", "12月晚霞", "#B65B47", "照片"),
      demoAsset(402, "IMG_4991.PNG", 1.9, "image", "shot", "快递单号截图", "#587691", "截图", { mediaSubtypes: 2 }),
      demoAsset(403, "MOV_1021.MOV", 42.0, "video", "night", "街头吉他 01:08", "#3A3730", "视频", { duration: 68 })
    ],
    year: [
      demoAsset(501, "MOV_0815.MOV", 68.4, "video", "mountain", "露营延时", "#3A546B", "视频", { duration: 94 }),
      demoAsset(502, "IMG_4210.HEIC", 3.6, "image", "park", "模糊废片", "#9C8E79", "模糊", {
        blurScore: 11,
        isUtility: true,
        utilityCategory: "blurry",
        utilityReason: "严重失焦或运动模糊（清晰度 11）"
      }),
      demoAsset(503, "IMG_4002.PNG", 2.2, "image", "dup", "订单截图", "#C49E4E", "截图", { mediaSubtypes: 2 })
    ],
    duplicates: [
      demoAsset(601, "IMG_3891 (副本).HEIC", 3.9, "image", "cat", "与 IMG_3891 完全一致", "#B85543", "重复"),
      demoAsset(602, "IMG_3912 (副本).PNG", 2.7, "image", "shot", "与 IMG_3912 完全一致", "#C9A654", "重复"),
      demoAsset(603, "IMG_4108 (副本).HEIC", 4.5, "image", "sunset", "与 IMG_4108 完全一致", "#4D6D89", "重复")
    ],
    videos: [
      demoAsset(701, "MOV_0982.MOV", 112.0, "video", "night", "4K 60fps · 01:26", "#2D2A24", "视频", { duration: 86 }),
      demoAsset(702, "MOV_0930.MOV", 46.5, "video", "mountain", "1080p · 00:54", "#485C6E", "视频", { duration: 54 }),
      demoAsset(703, "MOV_0877.MOV", 28.2, "video", "sunset", "1080p · 00:31", "#8E4B3C", "视频", { duration: 31 })
    ],
    screenshots: [
      demoAsset(801, "Screenshot_20251231_01.PNG", 3.2, "image", "shot", "系统截图 · 取件码", "#D1AE5E", "截图", {
        mediaSubtypes: 2,
        isUtility: true,
        utilityCategory: "expired_voucher",
        utilityReason: "命中过期凭证关键词「取件码」（已超过 38 天）",
        ocrSummary: "丰巢取件码 829104"
      }),
      demoAsset(802, "Screenshot_20251228_04.PNG", 2.8, "image", "dup", "系统截图 · 账单页面", "#A95140", "截图", {
        mediaSubtypes: 2,
        isUtility: true,
        utilityCategory: "document",
        utilityReason: "疑似报销凭证/账单（默认不勾选，防误删）",
        ocrSummary: "电子发票 合计金额 ¥268.00"
      }),
      demoAsset(803, "Screenshot_20251220_02.PNG", 3.6, "image", "shot", "系统截图 · 核销二维码", "#4A6D8C", "截图", {
        mediaSubtypes: 2,
        isUtility: true,
        utilityCategory: "qrcode",
        utilityReason: "大占比二维码/条码截图（拍摄已 28 天）",
        ocrSummary: "电影票核销二维码"
      })
    ],
    recordings: [
      demoAsset(901, "RPReplay_Final1765.MP4", 34.2, "video", "night", "屏幕录制 · 00:48", "#3C5D7A", "录屏", {
        duration: 48,
        mediaSubtypes: 32
      }),
      demoAsset(902, "RPReplay_Final1761.MP4", 16.4, "video", "shot", "屏幕录制 · 00:22", "#4E4A42", "录屏", {
        duration: 22,
        mediaSubtypes: 32
      })
    ],
    livephotos: [
      demoAsset(1001, "IMG_4910.HEIC", 5.3, "image", "cat", "Live Photos · 含 3s 动态片段", "#4A6D8C", "实况", {
        mediaSubtypes: 1
      })
    ],
    largevideos: [],
    utility: [
      demoAsset(1101, "Screenshot_20251015_09.PNG", 2.6, "image", "shot", "过期快递取件码", "#D1AE5E", "凭证", {
        mediaSubtypes: 2,
        isUtility: true,
        utilityCategory: "expired_voucher",
        utilityReason: "命中「取件码」且拍摄超过 60 天",
        ocrSummary: "菜鸟驿站 取件码 3-1-209"
      }),
      demoAsset(1102, "QR_Coupon_1102.PNG", 1.8, "image", "dup", "核销二维码截图", "#4A6D8C", "二维码", {
        mediaSubtypes: 2,
        isUtility: true,
        utilityCategory: "qrcode",
        utilityReason: "大占比二维码 · 无人脸 · 超过 14 天",
        ocrSummary: "线下活动入场核销码"
      }),
      demoAsset(1103, "Invoice_20251120.JPG", 3.1, "image", "shot", "差旅电子小票", "#8C6B4F", "文档", {
        isUtility: true,
        utilityCategory: "document",
        utilityReason: "文档/小票类内容（默认不勾选，防误删）",
        ocrSummary: "增值税电子普通发票 餐饮服务"
      }),
      demoAsset(1104, "IMG_4210.HEIC", 3.6, "image", "park", "口袋误拍模糊图", "#9C8E79", "模糊", {
        blurScore: 11,
        isUtility: true,
        utilityCategory: "blurry",
        utilityReason: "拉普拉斯清晰度极低（11）疑似失焦废片"
      }),
      demoAsset(1105, "MOV_0122.MOV", 4.4, "video", "night", "1.4 秒误触短视频", "#2D2A24", "误触", {
        duration: 1.4,
        isUtility: true,
        utilityCategory: "short_video",
        utilityReason: "误触短视频（仅 1.4 秒）"
      })
    ]
  };
}

export function createDemoAssetGroups(): AssetGroupDto[] {
  return [
    {
      groupId: 1,
      groupType: "exact",
      reclaimableBytes: Math.round(7.8 * MB),
      members: [
        {
          asset: demoAsset(2001, "IMG_3891.HEIC", 3.9, "image", "cat", "午后黑猫（原图）", "#1C1B17", "原图"),
          bestScore: 94.5,
          isRecommended: true,
          reasonTags: ["最清晰", "原图画质"]
        },
        {
          asset: demoAsset(2002, "IMG_3891 (副本).HEIC", 3.9, "image", "cat", "午后黑猫（副本 1）", "#A95140", "重复"),
          bestScore: 94.5,
          isRecommended: false,
          reasonTags: ["BLAKE3 完全一致"]
        },
        {
          asset: demoAsset(2003, "IMG_3891_bak.HEIC", 3.9, "image", "cat", "午后黑猫（副本 2）", "#A95140", "重复"),
          bestScore: 94.5,
          isRecommended: false,
          reasonTags: ["BLAKE3 完全一致"]
        }
      ]
    },
    {
      groupId: 2,
      groupType: "burst",
      reclaimableBytes: Math.round(13.2 * MB),
      members: [
        {
          asset: demoAsset(2011, "IMG_5128.HEIC", 6.9, "image", "sunset", "海边落日连拍 #1", "#C87B5A", "最佳"),
          bestScore: 92.8,
          isRecommended: true,
          reasonTags: ["美学最佳", "无人闭眼"]
        },
        {
          asset: demoAsset(2012, "IMG_5129.HEIC", 6.7, "image", "sunset", "海边落日连拍 #2", "#9E634A", "连拍"),
          bestScore: 76.4,
          isRecommended: false,
          reasonTags: ["轻微晃动"]
        },
        {
          asset: demoAsset(2013, "IMG_5130.HEIC", 6.5, "image", "sunset", "海边落日连拍 #3", "#7F5240", "连拍"),
          bestScore: 68.1,
          isRecommended: false,
          reasonTags: ["曝光偏暗"]
        }
      ]
    },
    {
      groupId: 3,
      groupType: "similar",
      reclaimableBytes: Math.round(4.9 * MB),
      members: [
        {
          asset: demoAsset(2021, "IMG_4899.HEIC", 5.2, "image", "coffee", "手冲咖啡 · 俯拍原图", "#C99864", "高分"),
          bestScore: 89.2,
          isRecommended: true,
          reasonTags: ["最清晰", "高分辨率"]
        },
        {
          asset: demoAsset(2022, "IMG_4900.JPG", 4.9, "image", "coffee", "手冲咖啡 · 相似构图", "#9C7A52", "相似"),
          bestScore: 78.6,
          isRecommended: false,
          reasonTags: ["视觉近似"]
        }
      ]
    }
  ];
}
