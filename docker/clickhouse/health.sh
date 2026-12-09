#!/bin/sh
# Health check. The password stays in the client argv inside this container.
pw=$(sed -n 's:.*<password>\(.*\)</password>:\1:p' /etc/clickhouse-server/users.d/password.xml)
exec clickhouse-client --password "$pw" --query "SELECT 1" >/dev/null
