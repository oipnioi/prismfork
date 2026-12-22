import { createI18n } from 'vue-i18n'

const messages = {
  en: {
    brand: {
      name: 'PrismFork',
      edition: 'Unified Edition',
      phaseBadge: 'Phase 0 Shell',
    },
    nav: {
      instances: 'Instances',
      playHub: 'Play Hub',
      servers: 'Servers Hub',
      create: 'Create / Download',
      settings: 'Settings',
      accounts: 'Accounts',
    },
    hero: {
      emptyTitle: 'Ready to launch',
      emptyMeta: 'Pure Rust + Tauri v2 + Vue 3 shell. No instances yet — Phase 1 adds SQLite, auth, and Java launch.',
      statusReady: 'READY',
      stats: 'Stats',
      launch: 'Launch',
      coop: 'Co-op',
      fix: 'Fix',
    },
    filters: {
      all: 'All Instances',
      java: 'Java Edition',
      bedrock: 'Bedrock Edition',
      searchPlaceholder: 'Search instances...',
      sortName: 'Sort: Name',
      sortLastPlayed: 'Sort: Last Played',
      sortPlaytime: 'Sort: Playtime',
    },
    empty: {
      title: 'No instances found',
      subtitle: 'Your PrismFork-RS workspace is ready. Instance creation and launching arrive in Phase 1.',
    },
    dock: {
      heading: 'INSTANCE ACTIONS',
      noneSelected: 'Select an instance to inspect actions.',
      engine: 'Engine',
      platform: 'Platform',
      version: 'Version',
    },
    placeholder: {
      title: '{section} — Planned',
      subtitle: 'This view is part of the phased PrismFork-RS roadmap and is not wired to backend stubs yet.',
    },
  },
  vi: {
    brand: {
      name: 'PrismFork',
      edition: 'Unified Edition',
      phaseBadge: 'Phase 0 Shell',
    },
    nav: {
      instances: 'Instance',
      playHub: 'Play Hub',
      servers: 'Servers Hub',
      create: 'Tạo / Tải về',
      settings: 'Cài đặt',
      accounts: 'Tài khoản',
    },
    hero: {
      emptyTitle: 'Sẵn sàng khởi chạy',
      emptyMeta: 'Giao diện Rust + Tauri v2 + Vue 3 thuần. Chưa có instance — Phase 1 sẽ bổ sung SQLite, đăng nhập và chạy Java.',
      statusReady: 'SẴN SÀNG',
      stats: 'Thống kê',
      launch: 'Chạy',
      coop: 'Co-op',
      fix: 'Sửa lỗi',
    },
    filters: {
      all: 'Tất cả',
      java: 'Java Edition',
      bedrock: 'Bedrock Edition',
      searchPlaceholder: 'Tìm instance...',
      sortName: 'Sắp xếp: Tên',
      sortLastPlayed: 'Sắp xếp: Chơi gần đây',
      sortPlaytime: 'Sắp xếp: Thời gian chơi',
    },
    empty: {
      title: 'Chưa có instance nào',
      subtitle: 'Không gian làm việc PrismFork-RS đã sẵn sàng. Tính năng tạo và chạy instance sẽ có ở Phase 1.',
    },
    dock: {
      heading: 'THAO TÁC INSTANCE',
      noneSelected: 'Chọn một instance để xem thao tác.',
      engine: 'Nền tảng lõi',
      platform: 'Hệ điều hành',
      version: 'Phiên bản',
    },
    placeholder: {
      title: '{section} — Đang lên kế hoạch',
      subtitle: 'Mục này thuộc lộ trình các Phase tiếp theo của PrismFork-RS và chưa gắn dữ liệu giả.',
    },
  },
}

export const i18n = createI18n({
  legacy: false,
  locale: 'en',
  fallbackLocale: 'en',
  messages,
})
