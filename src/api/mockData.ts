import type { AssetGroupDto, CategoryKey, ContentTag, LibraryOverview, MediaAssetDto } from "@/types/media";
import { buildDemoSceneSvgDataUri } from "@/utils/format";

export { createEmptyOverview } from "@/api/emptyOverview";

const MB = 1024 * 1024;
const mb = (n: number) => Math.round(n * MB);
const BASE_TS = Math.floor(new Date("2025-12-31T17:23:00+08:00").getTime() / 1000);

type AssetTuple = [number, string, number, "image" | "video", string, string, string, string, Partial<MediaAssetDto>?];

function demoAsset([id, filename, sizeMB, mediaType, scene, title, color, tag, extra]: AssetTuple): MediaAssetDto {
  const contentTags: ContentTag[] = mediaType === "video" ? [] :
    scene === "cat" ? ["cat", "phone"] :
    scene === "mountain" || scene === "sunset" ? ["scenery", "camera"] :
    scene === "coffee" ? ["food"] : scene === "park" ? ["dog"] :
    title.includes("订单") ? ["shopping"] : title.includes("账单") ? ["payment"] :
    scene === "shot" ? ["document"] : [];
  return {
    id, sourceType: "demo", sourceRoot: "/Users/demo/Pictures",
    externalId: `/Users/demo/Pictures/${filename}`, filename,
    formatExt: filename.split(".").pop()?.toLowerCase() || "heic",
    mediaType, isCloudOnly: false, fileSize: mb(sizeMB),
    duration: mediaType === "video" ? 32 : 0, takenAt: BASE_TS - id * 86400,
    width: 4032, height: 3024, mediaSubtypes: 0, scanStage: 3, reviewed: false,
    aestheticScore: 0.72, blurScore: 84, overallScore: Number((62 + ((id * 13) % 34) + 0.4).toFixed(1)),
    isUtility: false, utilityCategory: null, utilityReason: null, ocrSummary: null,
    contentTags, thumbUrl: buildDemoSceneSvgDataUri(scene, title),
    demoScene: scene, demoTitle: title, demoColor: color, demoTag: tag, ...extra
  };
}

const makeMonths = (pairs: ReadonlyArray<[number, number]>) =>
  pairs.map(([count, sizeMb], idx) => ({ month: idx + 1, count, sizeBytes: mb(sizeMb) }));

const MONTHLY_DATA: Array<[number, number, number, ReadonlyArray<[number, number]>]> = [
  [2026, 36, 148, [[3, 11.4], [2, 8.2], [4, 16.1], [5, 19.5], [6, 25.2], [3, 11.0], [2, 8.8], [3, 13.4], [2, 7.6], [3, 12.2], [2, 9.4], [1, 5.2]]],
  [2025, 83, 316, [[4, 14.2], [3, 9.8], [5, 18.4], [6, 21.0], [8, 29.5], [4, 15.2], [7, 24.6], [9, 33.1], [4, 14.0], [6, 22.4], [5, 19.1], [22, 94.8]]],
  [2024, 56, 192, [[3, 9.5], [4, 13.2], [5, 17.1], [4, 13.8], [9, 32.0], [3, 10.2], [6, 21.4], [5, 17.6], [4, 13.5], [7, 24.2], [3, 9.8], [3, 9.7]]],
  [2023, 46, 118, [[2, 5.1], [3, 7.4], [3, 7.8], [4, 10.2], [5, 12.8], [3, 7.6], [4, 10.5], [3, 7.9], [10, 26.4], [4, 10.1], [3, 7.2], [2, 5.0]]],
  [2022, 36, 58, [[2, 3.1], [2, 3.2], [3, 4.8], [3, 4.9], [4, 6.4], [2, 3.3], [5, 8.1], [6, 9.7], [3, 4.8], [2, 3.2], [2, 3.2], [2, 3.3]]],
  [2021, 23, 29, [[1, 1.2], [1, 1.3], [2, 2.5], [2, 2.4], [2, 2.6], [1, 1.3], [2, 2.5], [3, 3.8], [2, 2.5], [4, 5.1], [2, 2.5], [1, 1.3]]]
];

const HEATMAP_DATA: Array<[number, number, ReadonlyArray<[string, number]>]> = [
  [2026, 36, [["01-12", 3], ["02-14", 2], ["03-09", 4], ["04-18", 5], ["05-02", 6], ["06-21", 3], ["07-15", 2], ["08-08", 3], ["09-20", 2], ["10-04", 3], ["11-11", 2], ["12-03", 1]]],
  [2025, 83, [["01-19", 4], ["02-08", 3], ["03-22", 5], ["04-11", 6], ["05-03", 8], ["06-14", 4], ["07-26", 7], ["08-16", 9], ["09-24", 4], ["10-05", 6], ["11-18", 5], ["12-31", 22]]],
  [2024, 56, [["01-06", 3], ["02-17", 4], ["03-24", 5], ["04-13", 4], ["05-04", 9], ["06-09", 3], ["07-20", 6], ["08-11", 5], ["09-15", 4], ["10-03", 7], ["11-23", 3], ["12-28", 3]]]
];

const SCORE_COUNTS = [2, 4, 7, 12, 18, 29, 44, 51, 31, 11];
const TOP_TAGS: Array<[string, number, number]> = [
  ["scenery", 68, 112], ["cat", 44, 74], ["food", 36, 52], ["people", 28, 48],
  ["document", 21, 31], ["building", 17, 29], ["shopping", 11, 16], ["dog", 8, 14]
];

export function createDemoOverview(): LibraryOverview {
  const monthlyByYear = MONTHLY_DATA.map(([year, total, totalMb, pairs]) => ({
    year, total, totalBytes: mb(totalMb), months: makeMonths(pairs)
  }));
  return {
    hasRealData: false, totalCount: 259, unreviewedTotal: 259,
    totalBytes: mb(861), localBytes: mb(861), cloudBytes: 0,
    photosCount: 209, photosBytes: mb(273), videosCount: 50, videosBytes: mb(588),
    onThisDayCount: 1, duplicatesCount: 3, duplicatesBytes: mb(11.1),
    similarGroupsCount: 3, utilityCount: 6, utilityBytes: mb(15.5),
    screenshotsCount: 21, screenshotsBytes: mb(62.6), recordingsCount: 2, recordingsBytes: mb(50.6),
    livePhotosCount: 1, livePhotosBytes: mb(5.3), largeVideosCount: 0, largeVideosBytes: 0,
    weekBucket: { total: 7, pending: 7 }, monthBucket: { total: 17, pending: 17 }, yearBucket: { total: 36, pending: 36 },
    usageItems: [
      { id: "screenshots", title: "截图", desc: "系统截图", count: 21, sizeBytes: mb(62.6), mediaType: "image" },
      { id: "livephotos", title: "Live Photos", desc: "包含动态片段", count: 1, sizeBytes: mb(5.3), mediaType: "image" },
      { id: "largevideos", title: "大视频", desc: "单项超过 300 MB", count: 0, sizeBytes: 0, mediaType: "video" }
    ],
    formatBreakdown: [
      { id: "video", label: "MOV / MP4 视频（4K · 1080p）", sizeBytes: mb(588), count: 50, percent: 68 },
      { id: "heic", label: "HEIC 高效照片", sizeBytes: mb(202), count: 178, percent: 24 },
      { id: "png", label: "PNG 截图与无损图片", sizeBytes: mb(71), count: 31, percent: 8 }
    ],
    insights: {
      spanYears: 5, spanMonths: 6, spanRange: "2021 — 2026",
      peakYear: 2025, peakYearCount: 83, peakMonth: "2025.12", peakMonthCount: 22, peakDay: "2025.12.31", peakDayCount: 22,
      avgPerMonth: 6, activeMonths: 46,
      yearlyDistribution: [...monthlyByYear].reverse().map(({ year, total }) => ({ year, count: total })),
      peakYearMonthly: monthlyByYear[1].months,
      monthlyByYear,
      scoreDistribution: SCORE_COUNTS.map((count, i) => ({ min: i * 10, max: (i + 1) * 10, label: `${i * 10}~${(i + 1) * 10}`, count })),
      visionScoredCount: 209, totalScoredCount: 209, avgScore: 69.4, cleanedCount: 14,
      videoTotalDurationSecs: 2485, favoriteCount: 24, burstCount: 9,
      orientation: { landscapeCount: 142, portraitCount: 98, squareCount: 19 },
      device: { phoneCount: 176, cameraCount: 33, rawCount: 12 },
      hourlyDistribution: [2, 1, 0, 0, 0, 1, 4, 9, 12, 15, 18, 21, 19, 14, 16, 22, 28, 31, 19, 11, 7, 5, 3, 1],
      weekdayDistribution: [24, 21, 26, 28, 34, 68, 58],
      topTags: TOP_TAGS.map(([tag, count, sizeMb]) => ({ tag, count, sizeBytes: mb(sizeMb) })),
      dailyHeatmapByYear: HEATMAP_DATA.map(([year, total, days]) => ({ year, total, days: days.map(([md, count]) => ({ date: `${year}-${md}`, count })) })),
      largestAssets: (
        [
          [701, "MOV_0982.MOV", 112.0, "video", "night", "4K 60fps · 01:26", "#2D2A24", "视频", { duration: 86 }],
          [501, "MOV_0815.MOV", 68.4, "video", "mountain", "露营延时 · 01:34", "#3A546B", "视频", { duration: 94 }],
          [702, "MOV_0930.MOV", 46.5, "video", "mountain", "1080p · 00:54", "#485C6E", "视频", { duration: 54 }],
          [403, "MOV_1021.MOV", 42.0, "video", "night", "街头吉他 · 01:08", "#3A3730", "视频", { duration: 68 }],
          [901, "RPReplay_Final1765.MP4", 34.2, "video", "night", "屏幕录制 · 00:48", "#3C5D7A", "录屏", { duration: 48, mediaSubtypes: 32 }]
        ] as AssetTuple[]
      ).map(demoAsset)
    },
    freedTotalBytes: mb(48.6)
  };
}

export function createDemoCategoryMap(): Record<CategoryKey, MediaAssetDto[]> {
  const swipeDeck = (
    [
      [101, "IMG_5128.HEIC", 6.9, "image", "sunset", "冬日海边落日", "#C87B5A", "照片"],
      [102, "IMG_5104.HEIC", 4.2, "image", "cat", "午后小憩的猫", "#A98E6D", "照片"],
      [103, "Screenshot_1220.PNG", 2.8, "image", "shot", "行程备忘截图", "#B8A889", "截图", { mediaSubtypes: 2, isUtility: true, utilityCategory: "expired_voucher", utilityReason: "命中过期凭证关键词「取件码」（已超过 45 天）", ocrSummary: "驿站取件码 4-2-1088" }],
      [104, "IMG_4982.HEIC", 5.4, "image", "mountain", "清晨雪山湖泊", "#4E6D86", "照片"],
      [105, "MOV_1044.MOV", 18.5, "video", "night", "街角霓虹夜市", "#242129", "视频", { duration: 19 }],
      [106, "IMG_4899.HEIC", 3.7, "image", "coffee", "手冲咖啡与可颂", "#C99864", "照片"],
      [107, "IMG_4812.HEIC", 4.8, "image", "park", "草坪上的毛孩子", "#7E9B69", "照片"],
      [108, "IMG_4765 (副本).PNG", 3.1, "image", "dup", "重复保存的账单", "#A95140", "重复", { isUtility: true, utilityCategory: "document", utilityReason: "疑似文档/账单截图（默认不勾选，请人工确认）" }]
    ] as AssetTuple[]
  ).map(demoAsset);

  const list = (rows: AssetTuple[]) => rows.map(demoAsset);
  return {
    all: swipeDeck,
    smart_recommend: swipeDeck.map((item, idx) => ({
      ...item,
      recommendScore: idx % 3 === 0 ? 0.84 : idx % 3 === 1 ? 0.52 : 0.24,
      recommendMode: idx % 3 === 0 ? "high_risk" : idx % 3 === 1 ? "boundary" : "explore",
      recommendReasons: idx % 3 === 0 ? [item.isUtility ? "系统截图" : "观感评分偏低"] : idx % 3 === 1 ? ["犹豫项 · 画面偏糊"] : ["随机探索"]
    })),
    unreviewed: swipeDeck,
    random: swipeDeck.slice(0, 6),
    onthisday: list([[201, "IMG_2023_1216.HEIC", 4.2, "image", "sunset", "2023年往年今日", "#C48A47", "回忆"]]),
    week: list([
      [301, "IMG_5101.PNG", 2.4, "image", "shot", "聊天记录截图", "#C9A654", "截图", { mediaSubtypes: 2 }],
      [302, "IMG_5104.HEIC", 3.8, "image", "coffee", "咖啡店随拍", "#8C6B4F", "照片"],
      [303, "MOV_1044.MOV", 18.5, "video", "cat", "猫咪钻纸箱 00:19", "#2D2A24", "视频", { duration: 19 }]
    ]),
    month: list([
      [401, "IMG_4988.HEIC", 4.1, "image", "sunset", "12月晚霞", "#B65B47", "照片"],
      [402, "IMG_4991.PNG", 1.9, "image", "shot", "快递单号截图", "#587691", "截图", { mediaSubtypes: 2 }],
      [403, "MOV_1021.MOV", 42.0, "video", "night", "街头吉他 01:08", "#3A3730", "视频", { duration: 68 }]
    ]),
    year: list([
      [501, "MOV_0815.MOV", 68.4, "video", "mountain", "露营延时", "#3A546B", "视频", { duration: 94 }],
      [502, "IMG_4210.HEIC", 3.6, "image", "park", "模糊废片", "#9C8E79", "模糊", { blurScore: 11, isUtility: true, utilityCategory: "blurry", utilityReason: "严重失焦或运动模糊（清晰度 11）" }],
      [503, "IMG_4002.PNG", 2.2, "image", "dup", "订单截图", "#C49E4E", "截图", { mediaSubtypes: 2 }]
    ]),
    duplicates: list([
      [601, "IMG_3891 (副本).HEIC", 3.9, "image", "cat", "与 IMG_3891 完全一致", "#B85543", "重复"],
      [602, "IMG_3912 (副本).PNG", 2.7, "image", "shot", "与 IMG_3912 完全一致", "#C9A654", "重复"],
      [603, "IMG_4108 (副本).HEIC", 4.5, "image", "sunset", "与 IMG_4108 完全一致", "#4D6D89", "重复"]
    ]),
    videos: list([
      [701, "MOV_0982.MOV", 112.0, "video", "night", "4K 60fps · 01:26", "#2D2A24", "视频", { duration: 86 }],
      [702, "MOV_0930.MOV", 46.5, "video", "mountain", "1080p · 00:54", "#485C6E", "视频", { duration: 54 }],
      [703, "MOV_0877.MOV", 28.2, "video", "sunset", "1080p · 00:31", "#8E4B3C", "视频", { duration: 31 }]
    ]),
    screenshots: list([
      [801, "Screenshot_20251231_01.PNG", 3.2, "image", "shot", "系统截图 · 取件码", "#D1AE5E", "截图", { mediaSubtypes: 2, isUtility: true, utilityCategory: "expired_voucher", utilityReason: "命中过期凭证关键词「取件码」（已超过 38 天）", ocrSummary: "丰巢取件码 829104" }],
      [802, "Screenshot_20251228_04.PNG", 2.8, "image", "dup", "系统截图 · 账单页面", "#A95140", "截图", { mediaSubtypes: 2, isUtility: true, utilityCategory: "document", utilityReason: "疑似报销凭证/账单（默认不勾选，防误删）", ocrSummary: "电子发票 合计金额 ¥268.00" }],
      [803, "Screenshot_20251220_02.PNG", 3.6, "image", "shot", "系统截图 · 核销二维码", "#4A6D8C", "截图", { mediaSubtypes: 2, isUtility: true, utilityCategory: "qrcode", utilityReason: "大占比二维码/条码截图（拍摄已 28 天）", ocrSummary: "电影票核销二维码" }]
    ]),
    recordings: list([
      [901, "RPReplay_Final1765.MP4", 34.2, "video", "night", "屏幕录制 · 00:48", "#3C5D7A", "录屏", { duration: 48, mediaSubtypes: 32 }],
      [902, "RPReplay_Final1761.MP4", 16.4, "video", "shot", "屏幕录制 · 00:22", "#4E4A42", "录屏", { duration: 22, mediaSubtypes: 32 }]
    ]),
    livephotos: list([[1001, "IMG_4910.HEIC", 5.3, "image", "cat", "Live Photos · 含 3s 动态片段", "#4A6D8C", "实况", { mediaSubtypes: 1 }]]),
    largevideos: [],
    utility: list([
      [1101, "Screenshot_20251015_09.PNG", 2.6, "image", "shot", "过期快递取件码", "#D1AE5E", "凭证", { mediaSubtypes: 2, isUtility: true, utilityCategory: "expired_voucher", utilityReason: "命中「取件码」且拍摄超过 60 天", ocrSummary: "菜鸟驿站 取件码 3-1-209" }],
      [1102, "QR_Coupon_1102.PNG", 1.8, "image", "dup", "核销二维码截图", "#4A6D8C", "二维码", { mediaSubtypes: 2, isUtility: true, utilityCategory: "qrcode", utilityReason: "大占比二维码 · 无人脸 · 超过 14 天", ocrSummary: "线下活动入场核销码" }],
      [1103, "Invoice_20251120.JPG", 3.1, "image", "shot", "差旅电子小票", "#8C6B4F", "文档", { isUtility: true, utilityCategory: "document", utilityReason: "文档/小票类内容（默认不勾选，防误删）", ocrSummary: "增值税电子普通发票 餐饮服务" }],
      [1104, "IMG_4210.HEIC", 3.6, "image", "park", "口袋误拍模糊图", "#9C8E79", "模糊", { blurScore: 11, isUtility: true, utilityCategory: "blurry", utilityReason: "拉普拉斯清晰度极低（11）疑似失焦废片" }],
      [1105, "MOV_0122.MOV", 4.4, "video", "night", "1.4 秒误触短视频", "#2D2A24", "误触", { duration: 1.4, isUtility: true, utilityCategory: "short_video", utilityReason: "误触短视频（仅 1.4 秒）" }]
    ])
  };
}

export function createDemoAssetGroups(): AssetGroupDto[] {
  const member = (t: AssetTuple, bestScore: number, isRecommended: boolean, reasonTags: string[]) => ({
    asset: demoAsset(t), bestScore, isRecommended, reasonTags
  });
  return [
    {
      groupId: 1, groupType: "exact", reclaimableBytes: mb(7.8),
      members: [
        member([2001, "IMG_3891.HEIC", 3.9, "image", "cat", "午后黑猫（原图）", "#1C1B17", "原图"], 94.5, true, ["最清晰", "原图画质"]),
        member([2002, "IMG_3891 (副本).HEIC", 3.9, "image", "cat", "午后黑猫（副本 1）", "#A95140", "重复"], 94.5, false, ["BLAKE3 完全一致"]),
        member([2003, "IMG_3891_bak.HEIC", 3.9, "image", "cat", "午后黑猫（副本 2）", "#A95140", "重复"], 94.5, false, ["BLAKE3 完全一致"])
      ]
    },
    {
      groupId: 2, groupType: "burst", reclaimableBytes: mb(13.2),
      members: [
        member([2011, "IMG_5128.HEIC", 6.9, "image", "sunset", "海边落日连拍 #1", "#C87B5A", "最佳"], 92.8, true, ["美学最佳", "无人闭眼"]),
        member([2012, "IMG_5129.HEIC", 6.7, "image", "sunset", "海边落日连拍 #2", "#9E634A", "连拍"], 76.4, false, ["轻微晃动"]),
        member([2013, "IMG_5130.HEIC", 6.5, "image", "sunset", "海边落日连拍 #3", "#7F5240", "连拍"], 68.1, false, ["曝光偏暗"])
      ]
    },
    {
      groupId: 3, groupType: "similar", reclaimableBytes: mb(4.9),
      members: [
        member([2021, "IMG_4899.HEIC", 5.2, "image", "coffee", "手冲咖啡 · 俯拍原图", "#C99864", "高分"], 89.2, true, ["最清晰", "高分辨率"]),
        member([2022, "IMG_4900.JPG", 4.9, "image", "coffee", "手冲咖啡 · 相似构图", "#9C7A52", "相似"], 78.6, false, ["视觉近似"])
      ]
    }
  ];
}
