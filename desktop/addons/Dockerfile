FROM python:3.12-slim-trixie@sha256:191083cdf6c7bda8c76158983163ead5d5cf7b77cf3033e805bb0f5296f51b4b
ENV PATH=/usr/local/bin:/usr/local/sbin:/usr/sbin:/usr/bin:/sbin:/bin \
    PIP_DISABLE_PIP_VERSION_CHECK=1 DEBIAN_FRONTEND=noninteractive
WORKDIR /opt/pharen
COPY packages.json install.py ./
ARG TOOL
RUN python install.py "$TOOL"
COPY scan.py ./
ENV HOME=/tmp XDG_CACHE_HOME=/cache TRIVY_CACHE_DIR=/cache/trivy GRYPE_DB_CACHE_DIR=/cache/grype \
    GRYPE_CHECK_FOR_APP_UPDATE=false SYFT_CHECK_FOR_APP_UPDATE=false PYTHONDONTWRITEBYTECODE=1
USER 65534:65534
ENTRYPOINT ["/usr/local/bin/python","/opt/pharen/scan.py"]
