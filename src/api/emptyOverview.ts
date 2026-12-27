import type { LibraryOverview } from "@/types/media";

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
      { id: "screenshots", title: "截图", desc: "系统截图", count: 0, sizeBytes: 0, mediaType: "image" },
      { id: "livephotos", title: "Live Photos", desc: "包含动态片段", count: 0, sizeBytes: 0, mediaType: "image" },
      { id: "largevideos", title: "大视频", desc: `单项超过 ${largeVideoThresholdMb} MB`, count: 0, sizeBytes: 0, mediaType: "video" }
    ],
    formatBreakdown: [
      { id: "video", label: "MOV / MP4 视频", sizeBytes: 0, count: 0, percent: 0 },
      { id: "heic", label: "HEIC / HEIF 高效照片", sizeBytes: 0, count: 0, percent: 0 },
      { id: "png", label: "PNG 截图与无损图片", sizeBytes: 0, count: 0, percent: 0 },
      { id: "other", label: "JPG / RAW 与其他照片", sizeBytes: 0, count: 0, percent: 0 }
    ],
    insights: {
      spanYears: 0, spanMonths: 0, spanRange: "—",
      peakYear: 0, peakYearCount: 0, peakMonth: "—", peakMonthCount: 0, peakDay: "—", peakDayCount: 0,
      avgPerMonth: 0, activeMonths: 0,
      yearlyDistribution: [],
      peakYearMonthly: Array.from({ length: 12 }, (_, i) => ({ month: i + 1, count: 0, sizeBytes: 0 })),
      monthlyByYear: [],
      scoreDistribution: Array.from({ length: 10 }, (_, i) => ({ min: i * 10, max: (i + 1) * 10, label: `${i * 10}~${(i + 1) * 10}`, count: 0 })),
      visionScoredCount: 0, totalScoredCount: 0, avgScore: 0, cleanedCount: 0,
      videoTotalDurationSecs: 0, favoriteCount: 0, burstCount: 0,
      orientation: { landscapeCount: 0, portraitCount: 0, squareCount: 0 },
      device: { phoneCount: 0, cameraCount: 0, rawCount: 0 },
      hourlyDistribution: Array(24).fill(0),
      weekdayDistribution: Array(7).fill(0),
      topTags: [], dailyHeatmapByYear: [], largestAssets: []
    },
    freedTotalBytes: 0
  };
}
