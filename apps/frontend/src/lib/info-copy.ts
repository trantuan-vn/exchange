type Fact = { title: string; body: string };
type Explainer = Fact & { href?: string; link?: string };
type ProcedureBlurb = { code: string; title: string; body: string };
type KindBlurb = { kind: string; title: string; body: string };

export type InfoCopy = {
  fees: {
    title: string;
    lead: string;
    bps: string;
    facts: Fact[];
    current: string;
    upcoming: string;
    failed: string;
    emptyCurrent: string;
    emptyUpcoming: string;
    allMarkets: string;
    cols: { market: string; maker: string; taker: string; vat: string; effective: string };
  };
  disclosures: {
    title: string;
    lead: string;
    feesLink: string;
    kindsTitle: string;
    kinds: KindBlurb[];
    published: string;
    drill: string;
    empty: string;
    missing: string;
    loading: string;
    back: string;
  };
  procedures: {
    title: string;
    lead: string;
    issued: string;
    pending: string;
    unread: string;
    others: string;
    missing: string;
    loading: string;
    back: string;
    items: ProcedureBlurb[];
  };
  learn: {
    title: string;
    lead: string;
    published: string;
    basics: string;
    items: Explainer[];
  };
  support: {
    title: string;
    lead: string;
    subject: string;
    body: string;
    submit: string;
    login: string;
    sent: string;
    fail: string;
    yours: string;
    empty: string;
    aside: string;
    process: string;
    due: string;
    result: string;
    missing: string;
    loading: string;
    back: string;
    states: Record<string, string>;
  };
};

const vi: InfoCopy = {
  fees: {
    title: "Phí",
    lead: "Phí khớp lệnh tính bằng basis point trên giá trị khớp. Biểu dưới đây là nguồn tính phí. Bài viết không thay biểu này.",
    bps: "100 bps = 1%.",
    facts: [
      { title: "Maker", body: "Lệnh nằm chờ trong sổ. Trả phí maker khi được khớp." },
      { title: "Taker", body: "Lệnh khớp ngay với lệnh đang có trong sổ. Trả phí taker." },
      { title: "VAT", body: "Thuế trên phí, tính riêng bằng bps." },
    ],
    current: "Đang hiệu lực",
    upcoming: "Đã công bố, chưa tới ngày",
    failed: "Không đọc được biểu phí.",
    emptyCurrent: "Chưa có biểu phí hiệu lực.",
    emptyUpcoming: "Không có biểu phí sắp hiệu lực.",
    allMarkets: "Toàn sàn",
    cols: { market: "Cặp", maker: "Maker", taker: "Taker", vat: "VAT", effective: "Hiệu lực" },
  },
  disclosures: {
    title: "Công bố",
    lead: "Bản đã phát hành mới hiện ở đây: niêm yết, sự cố, báo cáo tài chính và diễn biến bất thường. Sự cố mức cao có tác động tới khách được công bố trong 24 giờ.",
    feesLink: "Biểu phí nằm ở trang Phí.",
    kindsTitle: "Loại bản",
    kinds: [
      { kind: "listing", title: "Niêm yết", body: "Thông báo khi một cặp được đưa lên sàn." },
      { kind: "incident", title: "Sự cố", body: "Sự cố mức cao có tác động tới khách được công bố trong 24 giờ." },
      { kind: "financial", title: "Tài chính", body: "Báo cáo theo kỳ đã phát hành." },
      { kind: "abnormal", title: "Bất thường", body: "Diễn biến giao dịch bất thường đã được công bố." },
      {
        kind: "knowledge",
        title: "Kiến thức",
        body: "Bài giải thích đã phát hành. Trang Kiến thức giữ phần đọc ngắn.",
      },
    ],
    published: "Đã phát hành",
    drill: "Diễn tập",
    empty: "Chưa có bản công bố.",
    missing: "Không tìm thấy bản này.",
    loading: "Đang tải",
    back: "Công bố",
  },
  procedures: {
    title: "Quy trình",
    lead: "Năm quy trình khách được đọc. Bản đầy đủ hiện khi đã ban hành. Phần tóm tắt dưới đây là nội dung chính.",
    issued: "Đã ban hành",
    pending: "Chưa ban hành",
    unread: "Không đọc được danh sách đã ban hành.",
    others: "Quy trình khác",
    missing: "Không tìm thấy quy trình này.",
    loading: "Đang tải",
    back: "Quy trình",
    items: [
      {
        code: "issuance",
        title: "Phát hành",
        body: "Sàn không bật phát hành tài sản. Mọi yêu cầu bật đều bị từ chối. Khi có ý kiến của Bộ Tài chính, pháp chế ban hành bản này và công bố trên kênh khách.",
      },
      {
        code: "custody",
        title: "Lưu ký",
        body: "Tài sản khách được ghi sổ tách khỏi tài sản của sàn. Nạp và rút đi qua đối soát. Khi đối soát lệch, rút bị ngắt cho đến khi hai nhân sự đối soát gỡ ngắt.",
      },
      {
        code: "trading",
        title: "Giao dịch và thanh toán",
        body: "Lệnh được khớp theo sổ lệnh. Phí và thuế lấy từ biểu đã công bố. Khi thị trường ngắt, lệnh đang mở giữ nguyên cho đến khi hai nhân sự hủy. Sàn không cam kết lợi nhuận.",
      },
      {
        code: "disclosure",
        title: "Công bố thông tin",
        body: "Công bố đã phát hành mới hiện trên kênh khách. Sự cố mức cao có tác động tới khách được công bố trong 24 giờ, hoặc được ghi nhận dưới ngưỡng bởi pháp chế. Biểu phí lấy từ lịch biểu, không lấy từ một bài viết.",
      },
      {
        code: "complaints",
        title: "Khiếu nại",
        body: "Khách mở vụ với chủ đề và nội dung. Hệ thống cấp mã vụ. Nhân sự hỗ trợ nhận vụ khi tên hiển thị của mình không nằm trong nội dung. Vụ đang mở là chưa nhận hoặc đã nhận. Đóng vụ ghi kết quả chấp nhận hoặc không chấp nhận, kèm nội dung trả lời. Khách chỉ xem vụ của mình.",
      },
    ],
  },
  learn: {
    title: "Kiến thức",
    lead: "Cách đọc sổ lệnh, cách tính phí, và rủi ro khi giao dịch. Bài đã công bố, nếu có, hiện ở trên cùng.",
    published: "Bài đã công bố",
    basics: "Cần biết",
    items: [
      {
        title: "Sổ lệnh",
        body: "Sổ xếp lệnh mua theo giá giảm dần và lệnh bán theo giá tăng dần. Khoảng giữa giá mua cao nhất và giá bán thấp nhất là chênh lệch. Lệnh chờ trong sổ là maker. Lệnh lấy thanh khoản có sẵn là taker.",
      },
      {
        title: "Phí",
        body: "Phí và VAT tính bằng basis point trên giá trị khớp. 100 bps bằng 1%. Biểu đang hiệu lực và biểu đã công bố nằm ở trang Phí.",
        href: "/fees",
        link: "Xem biểu phí",
      },
      {
        title: "Tài sản của khách",
        body: "Số dư khách được ghi sổ tách khỏi tài sản của sàn. Nạp và rút đi qua đối soát. Khi đối soát lệch, rút ngắt cho đến khi hai nhân sự gỡ ngắt.",
        href: "/procedures/custody",
        link: "Quy trình lưu ký",
      },
      {
        title: "Rủi ro",
        body: "Giá đi cả hai chiều và có thể mất vốn. Sàn khớp lệnh theo sổ. Sàn không cam kết lợi nhuận.",
      },
    ],
  },
  support: {
    title: "Hỗ trợ",
    lead: "Mở một vụ khiếu nại bằng chủ đề và nội dung. Sàn cấp mã vụ. Bạn chỉ xem được vụ của mình.",
    subject: "Chủ đề",
    body: "Nội dung",
    submit: "Gửi khiếu nại",
    login: "Đăng nhập để gửi và xem vụ của bạn.",
    sent: "Mã vụ",
    fail: "Không gửi được.",
    yours: "Vụ của bạn",
    empty: "Chưa có vụ nào.",
    aside:
      "Vụ đang mở là chưa nhận hoặc đã nhận. Khi đóng, kết quả là chấp nhận hoặc không chấp nhận, kèm nội dung trả lời. Nhân sự không nhận vụ nếu tên của họ nằm trong nội dung.",
    process: "Quy trình khiếu nại",
    due: "Hạn",
    result: "Kết quả",
    missing: "Không tìm thấy vụ này.",
    loading: "Đang tải",
    back: "Hỗ trợ",
    states: { open: "Chưa nhận", assigned: "Đã nhận", resolved: "Đã đóng" },
  },
};

const en: InfoCopy = {
  fees: {
    title: "Fees",
    lead: "Trading fees are basis points of the filled value. The schedule below is what gets charged. An article does not replace it.",
    bps: "100 bps = 1%.",
    facts: [
      { title: "Maker", body: "Rests on the book. Pays the maker fee when it fills." },
      { title: "Taker", body: "Takes liquidity already on the book. Pays the taker fee." },
      { title: "VAT", body: "Tax on the fee, charged separately in bps." },
    ],
    current: "In effect",
    upcoming: "Announced, not yet in effect",
    failed: "Could not load the fee schedule.",
    emptyCurrent: "No schedule is in effect.",
    emptyUpcoming: "Nothing is waiting to take effect.",
    allMarkets: "All markets",
    cols: { market: "Pair", maker: "Maker", taker: "Taker", vat: "VAT", effective: "Effective" },
  },
  disclosures: {
    title: "Disclosures",
    lead: "Only issued notices appear here: listings, incidents, financial reports, and abnormal trading. A high-severity incident that affects customers is published within 24 hours.",
    feesLink: "The fee schedule lives on the Fees page.",
    kindsTitle: "What gets published",
    kinds: [
      { kind: "listing", title: "Listing", body: "Notice when a pair is added." },
      {
        kind: "incident",
        title: "Incident",
        body: "A high-severity incident that affects customers is published within 24 hours.",
      },
      { kind: "financial", title: "Financial", body: "An issued report for a period." },
      { kind: "abnormal", title: "Abnormal", body: "Abnormal trading the venue has published." },
      { kind: "knowledge", title: "Learn", body: "An issued explainer. The Learn page keeps the short reading." },
    ],
    published: "Issued",
    drill: "Drill",
    empty: "Nothing has been published yet.",
    missing: "This notice was not found.",
    loading: "Loading",
    back: "Disclosures",
  },
  procedures: {
    title: "Procedures",
    lead: "Five procedures customers can read. The full text appears once a procedure is issued. The summaries below are the substance.",
    issued: "Issued",
    pending: "Not issued yet",
    unread: "Could not load the issued list.",
    others: "Other procedures",
    missing: "This procedure was not found.",
    loading: "Loading",
    back: "Procedures",
    items: [
      {
        code: "issuance",
        title: "Issuance",
        body: "The venue does not turn asset issuance on. Every request to enable it is refused. When the Ministry of Finance has given its view, legal issues this text and publishes it to customers.",
      },
      {
        code: "custody",
        title: "Custody",
        body: "Customer assets are booked apart from the venue's own assets. Deposits and withdrawals pass through reconciliation. When reconciliation breaks, withdrawals stay halted until two staff members lift the halt.",
      },
      {
        code: "trading",
        title: "Trading and settlement",
        body: "Orders match on the book. Fees and tax come from the published schedule. When a market is halted, open orders stay until two staff members cancel them. The venue does not promise a profit.",
      },
      {
        code: "disclosure",
        title: "Disclosure",
        body: "Only an issued disclosure is shown to customers. A high-severity incident that affects customers is published within 24 hours, or recorded as below the threshold by legal. The fee schedule comes from the fee calendar, not from an article.",
      },
      {
        code: "complaints",
        title: "Complaints",
        body: "A customer opens a case with a subject and a body. The system assigns a case code. Support staff can take a case only when their display name is not in the text. An open case is unassigned or assigned. Closing a case records upheld or rejected, with a reply. A customer sees only their own cases.",
      },
    ],
  },
  learn: {
    title: "Learn",
    lead: "How to read the book, how fees are charged, and the risk of trading. Issued articles, when there are any, appear at the top.",
    published: "Issued articles",
    basics: "Worth knowing",
    items: [
      {
        title: "The book",
        body: "Bids are ranked from high to low and asks from low to high. The gap between the best bid and the best ask is the spread. An order resting on the book is a maker. An order that takes liquidity already there is a taker.",
      },
      {
        title: "Fees",
        body: "Fees and VAT are basis points of the filled value. 100 bps is 1%. The live schedule and the announced schedule are on the Fees page.",
        href: "/fees",
        link: "View the schedule",
      },
      {
        title: "Customer assets",
        body: "Customer balances are booked apart from the venue's own assets. Deposits and withdrawals pass through reconciliation. When reconciliation breaks, withdrawals stay halted until two staff members lift the halt.",
        href: "/procedures/custody",
        link: "Custody procedure",
      },
      {
        title: "Risk",
        body: "Price moves both ways and you can lose money. The venue matches orders on the book. The venue does not promise a profit.",
      },
    ],
  },
  support: {
    title: "Support",
    lead: "Open a complaint with a subject and a body. The venue assigns a case code. You can see only your own cases.",
    subject: "Subject",
    body: "Details",
    submit: "Send complaint",
    login: "Log in to send a complaint and see your cases.",
    sent: "Case code",
    fail: "That did not send.",
    yours: "Your cases",
    empty: "No cases yet.",
    aside:
      "An open case is unassigned or assigned. Closing it records upheld or rejected, with a reply. Staff cannot take a case if their name is in the text.",
    process: "Complaints procedure",
    due: "Due",
    result: "Result",
    missing: "This case was not found.",
    loading: "Loading",
    back: "Support",
    states: { open: "Unassigned", assigned: "Assigned", resolved: "Closed" },
  },
};

export function infoCopy(locale: string): InfoCopy {
  return locale === "en" ? en : vi;
}

export function kindLabel(locale: string, kind: string): string {
  return infoCopy(locale).disclosures.kinds.find((item) => item.kind === kind)?.title ?? kind;
}

export function procedureByCode(locale: string, code: string) {
  return infoCopy(locale).procedures.items.find((item) => item.code === code);
}
