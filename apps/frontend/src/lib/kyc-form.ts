import { documentLabel, type PartyKind } from "@/lib/labels";

export type Owner = {
  full_name: string;
  id_kind: "national_id" | "passport";
  id_number: string;
  nationality: string;
};

export const DOC_KINDS: Record<PartyKind, string[]> = {
  vn_individual: ["id_front", "id_back", "face"],
  foreign_individual: ["passport"],
  vn_organization: ["registration", "resolution"],
  foreign_organization: ["registration", "resolution"],
};

export const FIELD_LABELS: Record<string, string> = {
  full_name: "Họ tên",
  date_of_birth: "Ngày sinh",
  nationality: "Quốc tịch",
  address: "Địa chỉ",
  national_id: "Số định danh",
  phone: "Điện thoại",
  passport_number: "Số hộ chiếu",
  tax_residency: "Nơi cư trú thuế",
  dedicated_account_ref: "Tài khoản chuyên dùng",
  legal_name: "Tên pháp lý",
  registration_number: "Số đăng ký",
  representative_name: "Người đại diện",
  representative_id: "Giấy tờ người đại diện",
};

export const DOCUMENT_HINTS: Record<string, string> = {
  id_front: "Ảnh mặt trước căn cước. JPEG, PNG hoặc PDF.",
  id_back: "Ảnh mặt sau căn cước. JPEG, PNG hoặc PDF.",
  face: "Ảnh rõ mặt, nhìn thẳng. JPEG, PNG hoặc PDF.",
  passport: "Trang ảnh hộ chiếu. JPEG, PNG hoặc PDF.",
  registration: "Giấy đăng ký doanh nghiệp. JPEG, PNG hoặc PDF.",
  resolution: "Nghị quyết ủy quyền giao dịch. JPEG, PNG hoặc PDF.",
};

export const MONTHS = [
  "Tháng 1",
  "Tháng 2",
  "Tháng 3",
  "Tháng 4",
  "Tháng 5",
  "Tháng 6",
  "Tháng 7",
  "Tháng 8",
  "Tháng 9",
  "Tháng 10",
  "Tháng 11",
  "Tháng 12",
];

export const COUNTRIES: { code: string; name: string }[] = [
  { code: "VN", name: "Việt Nam" },
  { code: "AF", name: "Afghanistan" },
  { code: "ZA", name: "Nam Phi" },
  { code: "AL", name: "Albania" },
  { code: "DZ", name: "Algeria" },
  { code: "AD", name: "Andorra" },
  { code: "AO", name: "Angola" },
  { code: "GB", name: "Vương quốc Anh" },
  { code: "AR", name: "Argentina" },
  { code: "AM", name: "Armenia" },
  { code: "AU", name: "Úc" },
  { code: "AT", name: "Áo" },
  { code: "AZ", name: "Azerbaijan" },
  { code: "BH", name: "Bahrain" },
  { code: "BD", name: "Bangladesh" },
  { code: "BY", name: "Belarus" },
  { code: "BE", name: "Bỉ" },
  { code: "BZ", name: "Belize" },
  { code: "BJ", name: "Benin" },
  { code: "BT", name: "Bhutan" },
  { code: "BO", name: "Bolivia" },
  { code: "BA", name: "Bosnia và Herzegovina" },
  { code: "BW", name: "Botswana" },
  { code: "BR", name: "Brazil" },
  { code: "BN", name: "Brunei" },
  { code: "BG", name: "Bulgaria" },
  { code: "BF", name: "Burkina Faso" },
  { code: "BI", name: "Burundi" },
  { code: "KH", name: "Campuchia" },
  { code: "CM", name: "Cameroon" },
  { code: "CA", name: "Canada" },
  { code: "CL", name: "Chile" },
  { code: "CO", name: "Colombia" },
  { code: "CG", name: "Congo" },
  { code: "CD", name: "Congo (CHDC)" },
  { code: "CR", name: "Costa Rica" },
  { code: "CI", name: "Bờ Biển Ngà" },
  { code: "HR", name: "Croatia" },
  { code: "CU", name: "Cuba" },
  { code: "CY", name: "Síp" },
  { code: "CZ", name: "Séc" },
  { code: "DK", name: "Đan Mạch" },
  { code: "DJ", name: "Djibouti" },
  { code: "DO", name: "Cộng hòa Dominica" },
  { code: "EC", name: "Ecuador" },
  { code: "EG", name: "Ai Cập" },
  { code: "SV", name: "El Salvador" },
  { code: "AE", name: "Các Tiểu vương quốc Ả Rập Thống nhất" },
  { code: "EE", name: "Estonia" },
  { code: "SZ", name: "Eswatini" },
  { code: "ET", name: "Ethiopia" },
  { code: "FJ", name: "Fiji" },
  { code: "PH", name: "Philippines" },
  { code: "FI", name: "Phần Lan" },
  { code: "FR", name: "Pháp" },
  { code: "GA", name: "Gabon" },
  { code: "GM", name: "Gambia" },
  { code: "GE", name: "Gruzia" },
  { code: "DE", name: "Đức" },
  { code: "GH", name: "Ghana" },
  { code: "GR", name: "Hy Lạp" },
  { code: "GT", name: "Guatemala" },
  { code: "GN", name: "Guinea" },
  { code: "GY", name: "Guyana" },
  { code: "HT", name: "Haiti" },
  { code: "NL", name: "Hà Lan" },
  { code: "KR", name: "Hàn Quốc" },
  { code: "US", name: "Hoa Kỳ" },
  { code: "HN", name: "Honduras" },
  { code: "HK", name: "Hồng Kông" },
  { code: "HU", name: "Hungary" },
  { code: "IS", name: "Iceland" },
  { code: "IN", name: "Ấn Độ" },
  { code: "ID", name: "Indonesia" },
  { code: "IR", name: "Iran" },
  { code: "IQ", name: "Iraq" },
  { code: "IE", name: "Ireland" },
  { code: "IL", name: "Israel" },
  { code: "IT", name: "Ý" },
  { code: "JM", name: "Jamaica" },
  { code: "JP", name: "Nhật Bản" },
  { code: "JO", name: "Jordan" },
  { code: "KZ", name: "Kazakhstan" },
  { code: "KE", name: "Kenya" },
  { code: "KW", name: "Kuwait" },
  { code: "KG", name: "Kyrgyzstan" },
  { code: "LA", name: "Lào" },
  { code: "LV", name: "Latvia" },
  { code: "LB", name: "Liban" },
  { code: "LY", name: "Libya" },
  { code: "LT", name: "Litva" },
  { code: "LU", name: "Luxembourg" },
  { code: "MO", name: "Macao" },
  { code: "MK", name: "Bắc Macedonia" },
  { code: "MG", name: "Madagascar" },
  { code: "MY", name: "Malaysia" },
  { code: "MV", name: "Maldives" },
  { code: "ML", name: "Mali" },
  { code: "MT", name: "Malta" },
  { code: "MA", name: "Maroc" },
  { code: "MX", name: "Mexico" },
  { code: "MD", name: "Moldova" },
  { code: "MC", name: "Monaco" },
  { code: "MN", name: "Mông Cổ" },
  { code: "ME", name: "Montenegro" },
  { code: "MZ", name: "Mozambique" },
  { code: "MM", name: "Myanmar" },
  { code: "NA", name: "Namibia" },
  { code: "NP", name: "Nepal" },
  { code: "NZ", name: "New Zealand" },
  { code: "NI", name: "Nicaragua" },
  { code: "NE", name: "Niger" },
  { code: "NG", name: "Nigeria" },
  { code: "NO", name: "Na Uy" },
  { code: "RU", name: "Nga" },
  { code: "OM", name: "Oman" },
  { code: "PK", name: "Pakistan" },
  { code: "PA", name: "Panama" },
  { code: "PG", name: "Papua New Guinea" },
  { code: "PY", name: "Paraguay" },
  { code: "PE", name: "Peru" },
  { code: "PL", name: "Ba Lan" },
  { code: "PT", name: "Bồ Đào Nha" },
  { code: "QA", name: "Qatar" },
  { code: "RO", name: "Romania" },
  { code: "RW", name: "Rwanda" },
  { code: "SA", name: "Ả Rập Xê Út" },
  { code: "SN", name: "Senegal" },
  { code: "RS", name: "Serbia" },
  { code: "SG", name: "Singapore" },
  { code: "SK", name: "Slovakia" },
  { code: "SI", name: "Slovenia" },
  { code: "SO", name: "Somalia" },
  { code: "ES", name: "Tây Ban Nha" },
  { code: "LK", name: "Sri Lanka" },
  { code: "SD", name: "Sudan" },
  { code: "SE", name: "Thụy Điển" },
  { code: "CH", name: "Thụy Sĩ" },
  { code: "SY", name: "Syria" },
  { code: "TW", name: "Đài Loan" },
  { code: "TJ", name: "Tajikistan" },
  { code: "TZ", name: "Tanzania" },
  { code: "TH", name: "Thái Lan" },
  { code: "TL", name: "Đông Timor" },
  { code: "TG", name: "Togo" },
  { code: "TT", name: "Trinidad và Tobago" },
  { code: "CN", name: "Trung Quốc" },
  { code: "TN", name: "Tunisia" },
  { code: "TR", name: "Thổ Nhĩ Kỳ" },
  { code: "TM", name: "Turkmenistan" },
  { code: "UG", name: "Uganda" },
  { code: "UA", name: "Ukraina" },
  { code: "UY", name: "Uruguay" },
  { code: "UZ", name: "Uzbekistan" },
  { code: "VE", name: "Venezuela" },
  { code: "YE", name: "Yemen" },
  { code: "ZM", name: "Zambia" },
  { code: "ZW", name: "Zimbabwe" },
];

export function fieldsFor(kind: PartyKind): string[] {
  switch (kind) {
    case "vn_individual":
      return ["full_name", "date_of_birth", "nationality", "address", "national_id", "phone"];
    case "foreign_individual":
      return [
        "full_name",
        "date_of_birth",
        "nationality",
        "address",
        "passport_number",
        "tax_residency",
        "dedicated_account_ref",
      ];
    case "vn_organization":
      return ["legal_name", "registration_number", "address", "representative_name", "representative_id"];
    case "foreign_organization":
      return [
        "legal_name",
        "registration_number",
        "address",
        "tax_residency",
        "representative_name",
        "representative_id",
      ];
  }
}

export function foldLetters(value: string): string {
  return value
    .normalize("NFD")
    .replace(/\p{M}/gu, "")
    .toLowerCase()
    .replace(/[^a-z]/g, "");
}

export function digitsOnly(value: string): string {
  return value.replace(/\D/g, "");
}

export function compactPhone(value: string): string {
  const trimmed = value.trim();
  const plus = trimmed.startsWith("+") ? "+" : "";
  return plus + digitsOnly(trimmed);
}

export function compactPassport(value: string): string {
  return value.replace(/[^A-Za-z0-9]/g, "").toUpperCase();
}

export function normalizeAlpha2(value: string): string {
  const trimmed = value.trim();
  const folded = foldLetters(trimmed);
  if (folded === "vn" || folded === "vietnam") return "VN";
  const byName = COUNTRIES.find((item) => foldLetters(item.name) === folded);
  if (byName) return byName.code;
  if (/^[A-Za-z]{2}$/.test(trimmed)) return trimmed.toUpperCase();
  return trimmed;
}

export function daysInMonth(year: number, month: number): number {
  return new Date(Date.UTC(year, month, 0)).getUTCDate();
}

export function isoFromParts(day: string, month: string, year: string): string {
  if (!day || !month || !year) return "";
  return `${year}-${month.padStart(2, "0")}-${day.padStart(2, "0")}`;
}

export function partsFromIso(value: string): { day: string; month: string; year: string } {
  const match = value.match(/^(\d{4})-(\d{2})-(\d{2})$/);
  if (!match?.[1] || !match[2] || !match[3]) return { day: "", month: "", year: "" };
  return { year: match[1], month: String(Number(match[2])), day: String(Number(match[3])) };
}

export function isIsoDate(value: string): boolean {
  if (!/^\d{4}-\d{2}-\d{2}$/.test(value)) return false;
  const [year, month, day] = value.split("-").map(Number);
  if (year === undefined || month === undefined || day === undefined) return false;
  const date = new Date(Date.UTC(year, month - 1, day));
  return date.getUTCFullYear() === year && date.getUTCMonth() === month - 1 && date.getUTCDate() === day;
}

export function prepareKycFields(kind: PartyKind, fields: Record<string, string>): Record<string, string> {
  const next = { ...fields };
  if (kind === "vn_individual") next.nationality = "VN";
  else if (next.nationality) next.nationality = normalizeAlpha2(next.nationality);
  if (next.tax_residency) next.tax_residency = normalizeAlpha2(next.tax_residency);
  if (next.national_id) next.national_id = digitsOnly(next.national_id);
  if (next.phone) next.phone = compactPhone(next.phone);
  if (next.passport_number) next.passport_number = compactPassport(next.passport_number);
  if (kind === "vn_organization" && next.representative_id) {
    next.representative_id = digitsOnly(next.representative_id);
  }
  if (kind === "foreign_organization" && next.representative_id) {
    next.representative_id = compactPassport(next.representative_id);
  }
  return next;
}

export function validateKycDraft(
  kind: PartyKind,
  fields: Record<string, string>,
  docs: Record<string, string>,
  owners: Owner[]
): Record<string, string> {
  const errors: Record<string, string> = {};
  for (const key of fieldsFor(kind)) {
    if (!(fields[key] ?? "").trim()) errors[key] = `Nhập ${(FIELD_LABELS[key] ?? key).toLowerCase()}.`;
  }
  if (fieldsFor(kind).includes("date_of_birth") && fields.date_of_birth) {
    const dob = fields.date_of_birth;
    if (!isIsoDate(dob) || dob < "1900-01-01" || dob > new Date().toISOString().slice(0, 10)) {
      errors.date_of_birth = "Nhập ngày sinh dạng ngày/tháng/năm.";
    }
  }
  if (kind === "foreign_individual" && fields.nationality) {
    if (!/^[A-Z]{2}$/.test(fields.nationality) || fields.nationality === "VN") {
      errors.nationality = "Chọn quốc tịch khác Việt Nam.";
    }
  }
  if ((kind === "foreign_individual" || kind === "foreign_organization") && fields.tax_residency) {
    if (!/^[A-Z]{2}$/.test(fields.tax_residency)) errors.tax_residency = "Chọn nơi cư trú thuế.";
  }
  if (kind === "vn_individual" && fields.national_id && !/^\d{12}$/.test(fields.national_id)) {
    errors.national_id = "Số định danh cần đúng 12 chữ số.";
  }
  if (kind === "vn_organization" && fields.representative_id && !/^\d{12}$/.test(fields.representative_id)) {
    errors.representative_id = "Số căn cước người đại diện cần đúng 12 chữ số.";
  }
  if (kind === "vn_individual" && fields.phone) {
    const phone = fields.phone.replace(/^\+/, "");
    if (!/^\d{8,15}$/.test(phone)) errors.phone = "Điện thoại cần 8 đến 15 chữ số.";
  }
  if (kind === "foreign_individual" && fields.passport_number) {
    if (!/^[A-Z0-9]{6,12}$/.test(fields.passport_number)) {
      errors.passport_number = "Hộ chiếu cần 6 đến 12 ký tự chữ và số.";
    }
  }
  if (kind === "foreign_organization" && fields.representative_id) {
    if (!/^[A-Z0-9]{6,12}$/.test(fields.representative_id)) {
      errors.representative_id = "Hộ chiếu người đại diện cần 6 đến 12 ký tự chữ và số.";
    }
  }
  for (const docKind of DOC_KINDS[kind]) {
    if (!docs[docKind]) errors[`doc.${docKind}`] = `Tải lên ${documentLabel(docKind).toLowerCase()}.`;
  }
  if (kind === "vn_organization" || kind === "foreign_organization") {
    const owner = owners[0];
    if (!owner?.full_name.trim()) errors.owner_name = "Nhập họ tên chủ sở hữu hưởng lợi.";
    if (!owner?.id_number.trim()) errors.owner_id = "Nhập số giấy tờ chủ sở hữu hưởng lợi.";
    if (owner && (kind === "foreign_organization" || owner.id_kind === "passport")) {
      const passport = compactPassport(owner.id_number);
      if (owner.id_number.trim() && !/^[A-Z0-9]{6,12}$/.test(passport)) {
        errors.owner_id = "Hộ chiếu cần 6 đến 12 ký tự chữ và số.";
      }
      if (!/^[A-Z]{2}$/.test(normalizeAlpha2(owner.nationality))) {
        errors.owner_nationality = "Chọn quốc tịch trên hộ chiếu.";
      }
    }
    if (owner && kind === "vn_organization" && owner.id_kind === "national_id") {
      if (owner.id_number.trim() && !/^\d{12}$/.test(digitsOnly(owner.id_number))) {
        errors.owner_id = "Số căn cước cần đúng 12 chữ số.";
      }
    }
  }
  return errors;
}

export function firstError(errors: Record<string, string>): string | null {
  const first = Object.values(errors)[0];
  return first ?? null;
}
