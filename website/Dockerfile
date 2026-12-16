# The website's pages: static files behind nginx. Downloads and /api/latest
# are answered by the account server's nginx in front of this one.
FROM public.ecr.aws/docker/library/nginx:1.29-alpine
COPY nginx.conf /etc/nginx/conf.d/default.conf
COPY site/ /usr/share/nginx/html/
# Cloudflare tells browsers to keep scripts and styles for hours, so their
# links carry a version from their content: a change is a new address.
RUN cd /usr/share/nginx/html \
 && version="$(cat styles.css app.js motion.js guide.js docs.js buy.js selfhost.js remote/remote.css remote/remote.js locales/*.json | md5sum | cut -c1-10)" \
 && sed -i "s/?v=dev/?v=${version}/g" index.html guide.html docs.html privacy.html buy.html selfhost.html refund.html app.js remote/index.html
