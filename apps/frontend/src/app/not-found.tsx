import Link from "next/link";

export default function NotFound() {
  return (
    <main className="flex min-h-[50vh] flex-col items-start justify-center px-4">
      <h1 className="text-xl text-text">Không tìm thấy trang này</h1>
      <Link href="/" className="mt-4 text-sm text-brand">
        Về trang chủ
      </Link>
    </main>
  );
}
